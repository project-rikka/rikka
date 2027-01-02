use rikka_nt_abi::{Handle, NtStatus, Plain};
use rikka_nt_kernel::subsystem::{DONE, Reply, SectionPart, User, copy_in, copy_out};

use super::contexts::{create_compatible_dc, delete_object, select_bitmap};
use super::dc::Target;
use super::dib::{BITFIELDS, Description, Header, MASKS_AT};
use super::gdi;
use super::objects::bytes_of;
use super::surface::{Format, Surface};
use super::table::{Bitmap, Gdi, GdiObject};

pub(super) fn duplicate(surface: &Surface) -> Option<Surface> {
    let mut copy = Surface::new(surface.width, surface.height, surface.format.clone(), false);
    for y in 0..surface.height {
        for x in 0..surface.width {
            copy.write(x, y, surface.read(x, y));
        }
    }
    Some(copy)
}

impl Gdi {
    pub(crate) fn duplicate_bitmap(&self, bitmap: u32) -> u32 {
        let Some(GdiObject::Bitmap(bitmap)) = self.get(bitmap) else {
            return 0;
        };
        let copy = duplicate(&bitmap.surface.lock());
        copy.map_or(0, |copy| insert_surface(copy, false))
    }
}

pub(crate) fn insert_surface(surface: Surface, is_section: bool) -> u32 {
    gdi().map_or(0, |gdi| {
        let bitmap = GdiObject::Bitmap(Bitmap::new(surface, is_section));
        gdi.insert(bitmap, 0)
    })
}

fn device_format(bits: u32) -> Option<Format> {
    Some(match bits {
        1 => Format::monochrome(),
        4 | 8 => Format::Indexed {
            bits: bits as u8,
            colors: (0..1u32 << bits)
                .map(|index| index * 255 / ((1 << bits) - 1) * 0x01_0101)
                .collect(),
        },
        16 => Format::Rgb16 {
            has_wide_green: true,
        },
        24 => Format::Rgb24,
        32 => Format::Rgb32,
        _ => return None,
    })
}

fn copy_device_rows(surface: &Surface, bits: u64, len: usize, writes: bool) -> usize {
    let row_len = (surface.width as usize * surface.format.bits() as usize).div_ceil(16) * 2;
    let rows = (len / row_len.max(1)).min(surface.height as usize);
    let mut copied = 0;
    for y in 0..rows {
        let at = surface.address() + (y * surface.stride) as u64;
        let from = bits + (y * row_len) as u64;
        let mut row = vec![0; row_len];
        let done = if writes {
            copy_in(from, &mut row).and_then(|()| copy_out(at, &row))
        } else {
            copy_in(at, &mut row).and_then(|()| copy_out(from, &row))
        };
        if done.is_err() {
            break;
        }
        copied += row_len;
    }
    copied
}

pub(crate) fn create_bitmap(
    width: i32,
    height: i32,
    planes: u32,
    bits_per_pixel: u32,
    bits: User<u8>,
) -> u32 {
    let height = height.abs();
    let Some(format) = device_format(planes * bits_per_pixel) else {
        return 0;
    };
    if width <= 0 || height == 0 {
        return gdi().map_or(0, |gdi| gdi.stock(super::table::STOCK_DEFAULT_BITMAP));
    }
    let surface = Surface::new(width, height, format, false);
    if let Some(bits) = bits.given() {
        copy_device_rows(&surface, bits.address(), usize::MAX, true);
    }
    insert_surface(surface, false)
}

pub(crate) fn create_compatible_bitmap(dc: u32, width: i32, height: i32) -> u32 {
    let Some(gdi) = gdi() else {
        return 0;
    };
    if width <= 0 || height <= 0 {
        return gdi.stock(super::table::STOCK_DEFAULT_BITMAP);
    }
    let format = gdi
        .dc(dc)
        .and_then(|dc| {
            let dc = dc.lock();
            if dc.target != Target::Memory {
                return None;
            }
            match gdi.get(dc.bitmap)? {
                GdiObject::Bitmap(bitmap) => Some(bitmap.surface.lock().format.clone()),
                _ => None,
            }
        })
        .unwrap_or(Format::Rgb32);
    insert_surface(Surface::new(width, height, format, false), false)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn create_dib_section(
    dc: u32,
    section: Handle,
    offset: u32,
    info: User<Header>,
    usage: u32,
    _header_len: u32,
    _flags: u32,
    _color_space: u64,
    bits: User<u64>,
) -> u32 {
    let Some(gdi) = gdi() else {
        return 0;
    };
    let Ok(description) = Description::read(info, usage, &gdi.palette_of(dc)) else {
        return 0;
    };
    let surface = if section.0 == 0 {
        Surface::for_program(
            description.width,
            description.height,
            description.format.clone(),
            description.is_bottom_up,
        )
    } else {
        rikka_nt_kernel::subsystem::map_section(section)
            .map(|base| description.surface_over(base + u64::from(offset)))
    };
    let Ok(surface) = surface else {
        return 0;
    };
    if let Some(bits) = bits.given()
        && bits.write(surface.address()).is_err()
    {
        return 0;
    }
    insert_surface(surface, true)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn create_session_dib_section(
    dc: u32,
    section: Handle,
    offset: u32,
    info: User<Header>,
    usage: u32,
    _header_len: u32,
    _flags: u32,
    _color_space: u64,
) -> u32 {
    let make = || {
        let gdi = gdi()?;
        let description = Description::read(info, usage, &gdi.palette_of(dc)).ok()?;
        let (width, height) = (description.width, description.height);
        let format = description.format;
        let len = Surface::len_for(width, height, &format);
        let part = SectionPart::new(section, offset as usize, len).ok()?;
        let surface = Surface::in_section(part, width, height, format, description.is_bottom_up);
        Some(gdi.shared_bitmap(surface))
    };
    make().unwrap_or_default()
}

const BITMAP_IS_STOCK: u32 = 1;

pub(crate) fn set_bitmap_attributes(bitmap: u32, attributes: u32) -> u32 {
    if attributes != BITMAP_IS_STOCK {
        return 0;
    }
    gdi().map_or(0, |gdi| gdi.set_stock(bitmap, true))
}

pub(crate) fn clear_bitmap_attributes(bitmap: u32, attributes: u32) -> u32 {
    if attributes != BITMAP_IS_STOCK {
        return 0;
    }
    gdi().map_or(0, |gdi| gdi.set_stock(bitmap, false))
}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub(crate) struct MemoryDc {
    memory: u64,
    format: u32,
    width: u32,
    height: u32,
    row_len: u32,
    device: u64,
    colors: u64,
    dc: u64,
    bitmap: u64,
}

unsafe impl Plain for MemoryDc {}

pub(crate) fn create_memory_dc(request: User<MemoryDc>) -> Reply {
    const COLORS: usize = 256;
    let mut asked = request.read()?;
    let format = match asked.format {
        20 => Format::Rgb24,
        21 | 22 => Format::Rgb32,
        23 => Format::Rgb16 {
            has_wide_green: true,
        },
        24 | 25 => Format::Rgb16 {
            has_wide_green: false,
        },
        41 => Format::Indexed {
            bits: 8,
            colors: (0..COLORS)
                .map(|index| {
                    let entry = User::<[u8; 4]>::new(asked.colors).at(index).read()?;
                    let [red, green, blue, _] = entry;
                    Ok(u32::from_le_bytes([blue, green, red, 0]))
                })
                .collect::<Result<_, NtStatus>>()?,
        },
        _ => return Err(NtStatus::INVALID_PARAMETER),
    };
    let mut surface = Surface::over(
        asked.memory as usize,
        asked.width as i32,
        asked.height as i32,
        format,
        false,
    );
    surface.stride = asked.row_len as usize;
    let bitmap = insert_surface(surface, true);
    let dc = create_compatible_dc(0);
    if bitmap == 0 || dc == 0 {
        return Err(NtStatus::NO_MEMORY);
    }
    select_bitmap(dc, bitmap);
    asked.dc = dc.into();
    asked.bitmap = bitmap.into();
    request.write(asked)?;
    DONE
}

pub(crate) fn destroy_memory_dc(request: User<[u64; 2]>) -> Reply {
    for handle in request.read()? {
        delete_object(handle as u32);
    }
    DONE
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn create_dib_bitmap(
    dc: u32,
    width: i32,
    height: i32,
    initializes: u32,
    bits: User<u8>,
    info: User<Header>,
    usage: u32,
    _info_len: u32,
    _bits_len: u32,
    flags: u32,
    _transform: u64,
) -> u32 {
    const INITIALIZES: u32 = 4;
    const CREATES_SECTION: u32 = 2;
    let Some(gdi) = gdi() else {
        return 0;
    };
    let palette = gdi.palette_of(dc);
    let described = info
        .given()
        .and_then(|info| Description::read(info, usage, &palette).ok());
    let format = match &described {
        Some(description) if flags & CREATES_SECTION != 0 => description.format.clone(),
        _ => Format::Rgb32,
    };
    let mut surface = Surface::new(width.max(1), height.abs().max(1), format, false);
    if initializes & INITIALIZES != 0
        && let (Some(bits), Some(description)) = (bits.given(), described)
        && bits.read().is_ok()
        && let Ok(given) = description.picture_at(bits.address())
    {
        for y in 0..surface.height.min(given.height) {
            for x in 0..surface.width.min(given.width) {
                surface.write(x, y, given.read(x, y));
            }
        }
    }
    insert_surface(surface, false)
}

pub(crate) fn set_bitmap_bits(bitmap: u32, len: u32, bits: User<u8>) -> i32 {
    match gdi().and_then(|gdi| gdi.get(bitmap)) {
        Some(GdiObject::Bitmap(bitmap)) => {
            let surface = bitmap.surface.lock();
            copy_device_rows(&surface, bits.address(), len as usize, true) as i32
        }
        _ => 0,
    }
}

pub(crate) fn bitmap_bits(bitmap: u32, len: u32, bits: User<u8>) -> i32 {
    match gdi().and_then(|gdi| gdi.get(bitmap)) {
        Some(GdiObject::Bitmap(bitmap)) => {
            let surface = bitmap.surface.lock();
            if bits.is_null() {
                let row = (surface.width as usize * surface.format.bits() as usize).div_ceil(16);
                return (row * 2 * surface.height as usize) as i32;
            }
            copy_device_rows(&surface, bits.address(), len as usize, false) as i32
        }
        _ => 0,
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn dib_bits(
    dc: u32,
    bitmap: u32,
    first: u32,
    count: u32,
    bits: User<u8>,
    info: User<Header>,
    usage: u32,
    _bits_len: u32,
    _info_len: u32,
) -> i32 {
    let Some(gdi) = gdi() else {
        return 0;
    };
    let Some(GdiObject::Bitmap(bitmap)) = gdi.get(bitmap) else {
        return 0;
    };
    let surface = bitmap.surface.lock();
    let Ok(asked) = info.read() else {
        return 0;
    };
    if asked.bits == 0 {
        let depth = surface.format.bits();
        let described = Header {
            len: asked.len,
            width: surface.width,
            height: surface.height,
            planes: 1,
            bits: depth as u16,
            compression: if matches!(depth, 16 | 32) {
                BITFIELDS
            } else {
                0
            },
            image_len: (surface.stride * surface.height as usize) as u32,
            ..Header::default()
        };
        return info.write(described).is_ok().into();
    }
    if asked.compression == BITFIELDS {
        const SHORT_MASKS: [u32; 3] = [0xf800, 0x07e0, 0x001f];
        let masks = if asked.bits == 16 {
            let own = surface.format.masks();
            own.filter(|_| surface.format.bits() == 16)
                .unwrap_or(SHORT_MASKS)
        } else {
            Format::USUAL_MASKS
        };
        if info.byte_offset(MASKS_AT).cast().write_all(&masks).is_err() {
            return 0;
        }
    }
    let Ok(description) = Description::read(info, usage, &gdi.palette_of(dc)) else {
        return 0;
    };
    if let Format::Indexed { bits, .. } = &description.format {
        let table = info.byte_offset(asked.len as usize).cast::<u32>();
        let colors: Vec<u32> = match &surface.format {
            Format::Indexed { colors, .. } => colors.clone(),
            _ => (0..1u32 << bits)
                .map(|index| index * 255 / ((1 << bits) - 1) * 0x01_0101)
                .collect(),
        };
        if usage == 0
            && table
                .write_all(&colors[..colors.len().min(1 << bits)])
                .is_err()
        {
            return 0;
        }
    }
    let Some(bits) = bits.given() else {
        return surface.height;
    };
    let Ok(description) = Description::read(info, usage, &gdi.palette_of(dc)) else {
        return 0;
    };
    let lines = (count as i32).min(surface.height - first as i32).max(0);
    let mut rows = description;
    rows.height = lines;
    let mut target = rows.surface_over(bits.address());
    let probe = [
        bits.address(),
        bits.address() + target.len().saturating_sub(1) as u64,
    ];
    if probe.iter().any(|&at| User::<u8>::new(at).read().is_err()) {
        return 0;
    }
    for line in 0..lines {
        let (from, to) = if rows.is_bottom_up {
            (surface.height - 1 - first as i32 - line, lines - 1 - line)
        } else {
            (first as i32 + line, line)
        };
        for x in 0..surface.width.min(target.width) {
            target.write(x, to, surface.read(x, from));
        }
    }
    lines
}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
struct BitmapDescription {
    kind: i32,
    width: i32,
    height: i32,
    stride: i32,
    planes: u16,
    bits_per_pixel: u16,
    padding: u32,
    bits: u64,
}

unsafe impl Plain for BitmapDescription {}

pub(super) fn describe_bitmap(bitmap: &Bitmap, wants_section: bool) -> Vec<u8> {
    let surface = bitmap.surface.lock();
    let bits = surface.format.bits();
    let mut described = bytes_of(BitmapDescription {
        kind: 0,
        width: surface.width,
        height: surface.height,
        stride: surface.stride as i32,
        planes: 1,
        bits_per_pixel: bits as u16,
        padding: 0,
        bits: if bitmap.is_section {
            surface.address()
        } else {
            0
        },
    });
    if bitmap.is_section && wants_section {
        const SECTION_LEN: usize = 4 + 8 + 8;
        let masks = surface.format.masks();
        let colors_used = match &surface.format {
            Format::Indexed { colors, .. } => colors.len() as u32,
            _ => 0,
        };
        described.extend(bytes_of(Header {
            len: size_of::<Header>() as u32,
            width: surface.width,
            height: surface.height,
            planes: 1,
            bits: bits as u16,
            compression: if masks.is_some() { BITFIELDS } else { 0 },
            image_len: (surface.stride * surface.height as usize) as u32,
            colors_used,
            ..Header::default()
        }));
        described.extend(bytes_of(masks.unwrap_or_default()));
        described.extend([0; SECTION_LEN]);
    }
    described
}

pub(crate) fn is_monochrome(bitmap: u32) -> bool {
    let bitmap = gdi().and_then(|gdi| gdi.get(bitmap));
    matches!(bitmap, Some(GdiObject::Bitmap(bitmap)) if bitmap.surface.lock().format.bits() == 1)
}

pub(crate) fn has_no_device_bitmap() -> u64 {
    0
}
