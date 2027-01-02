use rikka_nt_abi::{NtStatus, Plain};
use rikka_nt_kernel::subsystem::User;

use super::runs::expanded;
use super::surface::{Format, Surface, from_color_ref, stride_for};

const RUNS_OF_BYTES: u32 = 1;
const RUNS_OF_HALVES: u32 = 2;
pub(super) const BITFIELDS: u32 = 3;
pub(super) const MASKS_AT: usize = 40;
const PALETTE_COLORS: u32 = 1;
const SIZE_LIMIT: i32 = 0x8000;

#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub(crate) struct Header {
    pub(crate) len: u32,
    pub(crate) width: i32,
    pub(crate) height: i32,
    pub(crate) planes: u16,
    pub(crate) bits: u16,
    pub(crate) compression: u32,
    pub(crate) image_len: u32,
    pub(crate) x_density: i32,
    pub(crate) y_density: i32,
    pub(crate) colors_used: u32,
    pub(crate) colors_important: u32,
}

unsafe impl Plain for Header {}

#[derive(Clone, Debug)]
pub(crate) struct Description {
    pub(crate) header: Header,
    pub(crate) width: i32,
    pub(crate) height: i32,
    pub(crate) is_bottom_up: bool,
    pub(crate) format: Format,
    is_indexed_by_palette: bool,
}

impl Description {
    pub(crate) fn bits_offset(&self) -> u64 {
        const MASKS_LEN: usize = 12;
        let entry_len = if self.is_indexed_by_palette { 2 } else { 4 };
        let table = match &self.format {
            Format::Indexed { colors, .. } => colors.len() * entry_len,
            _ if self.header.compression == BITFIELDS => MASKS_LEN,
            _ => 0,
        };
        (self.header.len as usize + table) as u64
    }

    pub(crate) fn bits_len(&self) -> usize {
        if matches!(self.header.compression, RUNS_OF_BYTES | RUNS_OF_HALVES) {
            return self.header.image_len as usize;
        }
        stride_for(self.width, self.format.bits()) * self.height as usize
    }

    pub(crate) fn read(at: User<Header>, usage: u32, palette: &[u32]) -> Result<Self, NtStatus> {
        const CORE_HEADER_LEN: u32 = 12;
        let len = at.cast::<u32>().read()?;
        let mut header = Header::default();
        let is_core = len == CORE_HEADER_LEN;
        if is_core {
            let [width, height, planes, bits] = at.byte_offset(4).cast::<[u16; 4]>().read()?;
            header.len = len;
            header.width = width.into();
            header.height = height.into();
            header.planes = planes;
            header.bits = bits;
        } else {
            header = at.read()?;
        }
        let height = header
            .height
            .checked_abs()
            .ok_or(NtStatus::INVALID_PARAMETER)?;
        if !(1..=SIZE_LIMIT).contains(&header.width) || !(0..=SIZE_LIMIT).contains(&height) {
            return Err(NtStatus::INVALID_PARAMETER);
        }
        let table = at.byte_offset(len as usize);
        let format = match header.bits {
            bits @ (1 | 4 | 8) => {
                let most = 1u32 << bits;
                let count = match header.colors_used {
                    0 => most,
                    used => used.min(most),
                } as usize;
                let colors = if usage == PALETTE_COLORS {
                    (0..count)
                        .map(|index| {
                            let entry: u16 = table.cast().at(index).read()?;
                            let color = palette.get(usize::from(entry)).copied();
                            Ok(from_color_ref(color.unwrap_or_default()) & 0xff_ffff)
                        })
                        .collect::<Result<_, NtStatus>>()?
                } else if is_core {
                    (0..count)
                        .map(|index| {
                            let [blue, green, red] = table.cast::<[u8; 3]>().at(index).read()?;
                            Ok(u32::from_le_bytes([blue, green, red, 0]))
                        })
                        .collect::<Result<_, NtStatus>>()?
                } else {
                    (0..count)
                        .map(|index| Ok(table.cast::<u32>().at(index).read()? & 0xff_ffff))
                        .collect::<Result<_, NtStatus>>()?
                };
                Format::Indexed {
                    bits: bits as u8,
                    colors,
                }
            }
            16 => {
                let green: u32 = if header.compression == BITFIELDS {
                    at.byte_offset(MASKS_AT).cast().at(1).read()?
                } else {
                    0
                };
                Format::Rgb16 {
                    has_wide_green: green == 0x07e0,
                }
            }
            24 => Format::Rgb24,
            32 if header.compression == BITFIELDS => {
                Format::with_masks(at.byte_offset(MASKS_AT).cast().read()?)
            }
            32 => Format::Rgb32,
            bits => {
                tracing::debug!(bits, "unknown bitmap depth");
                return Err(NtStatus::INVALID_PARAMETER);
            }
        };
        Ok(Self {
            width: header.width,
            height,
            is_bottom_up: header.height > 0,
            header,
            format,
            is_indexed_by_palette: usage == PALETTE_COLORS,
        })
    }

    pub(crate) fn picture_at(&self, bits: u64) -> Result<Surface, NtStatus> {
        let is_half = match self.header.compression {
            RUNS_OF_BYTES => false,
            RUNS_OF_HALVES => true,
            _ => return Ok(self.surface_over(bits)),
        };
        let runs = User::<u8>::new(bits).read_all(self.header.image_len as usize)?;
        let format = self.format.clone();
        let mut picture = Surface::new(self.width, self.height, format, self.is_bottom_up);
        let (width, height) = (self.width as usize, self.height as usize);
        picture.fill_rows(&expanded(&runs, is_half, width, height, picture.stride));
        Ok(picture)
    }

    pub(crate) fn surface_over(&self, bits: u64) -> Surface {
        Surface::over(
            bits as usize,
            self.width,
            self.height,
            self.format.clone(),
            self.is_bottom_up,
        )
    }
}
