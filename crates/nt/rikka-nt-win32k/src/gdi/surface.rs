use rikka_nt_abi::NtStatus;
use rikka_nt_kernel::subsystem::{Protect, SectionPart, allocate, process_id, release};
use rikka_simd::Level;

use super::rows;
use crate::geometry::{Point, Rect, Region};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Format {
    Indexed { bits: u8, colors: Vec<u32> },
    Rgb16 { has_wide_green: bool },
    Rgb24,
    Rgb32,
    Masked32([u32; 3]),
}

const FULL_LEVEL: u32 = u8::MAX as u32;

fn rescaled(level: u32, most: u32, new_most: u32) -> u32 {
    let (level, most, new_most) = (u64::from(level), u64::from(most), u64::from(new_most));
    ((level * new_most + most / 2) / most) as u32
}

fn channel(value: u32, mask: u32) -> u32 {
    if mask == 0 {
        return 0;
    }
    let shift = mask.trailing_zeros();
    rescaled((value & mask) >> shift, mask >> shift, FULL_LEVEL)
}

fn channel_into(level: u8, mask: u32) -> u32 {
    if mask == 0 {
        return 0;
    }
    let shift = mask.trailing_zeros();
    rescaled(level.into(), FULL_LEVEL, mask >> shift) << shift & mask
}

fn unused_by([red, green, blue]: [u32; 3]) -> u32 {
    const ALPHA: u32 = 0xff00_0000;
    if (red | green | blue) & ALPHA == 0 {
        ALPHA
    } else {
        0
    }
}

impl Format {
    pub(super) const USUAL_MASKS: [u32; 3] = [0xff_0000, 0xff00, 0xff];

    pub(super) fn with_masks(masks: [u32; 3]) -> Self {
        if masks == Self::USUAL_MASKS || masks == [0; 3] {
            Self::Rgb32
        } else {
            Self::Masked32(masks)
        }
    }

    pub(crate) fn bits(&self) -> u32 {
        match self {
            Self::Indexed { bits, .. } => (*bits).into(),
            Self::Rgb16 { .. } => 16,
            Self::Rgb24 => 24,
            Self::Rgb32 | Self::Masked32(_) => 32,
        }
    }

    pub(super) fn masks(&self) -> Option<[u32; 3]> {
        match self {
            Self::Rgb16 {
                has_wide_green: true,
            } => Some([0xf800, 0x07e0, 0x001f]),
            Self::Rgb16 {
                has_wide_green: false,
            } => Some([0x7c00, 0x03e0, 0x001f]),
            Self::Masked32(masks) => Some(*masks),
            _ => None,
        }
    }

    pub(crate) fn monochrome() -> Self {
        Self::Indexed {
            bits: 1,
            colors: vec![0x00_0000, 0xff_ffff],
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Writes {
    All,
    Changed,
}

const UNTOUCHED: u32 = 0xff00_0000;

#[derive(Clone, Copy, Debug, Default)]
#[repr(align(64))]
struct CacheLine {
    _pixels: [u32; 16],
}

#[derive(Debug)]
enum Memory {
    Kernel(Box<[CacheLine]>),
    Program { base: usize, process: u32 },
    Foreign(usize),
    Section(SectionPart),
}

impl Memory {
    fn base(&self) -> usize {
        match self {
            Self::Kernel(lines) => lines.as_ptr() as usize,
            Self::Program { base, .. } | Self::Foreign(base) => *base,
            Self::Section(part) => part.address(),
        }
    }
}

#[derive(Debug)]
pub(crate) struct Surface {
    memory: Memory,
    len: usize,
    pub(crate) width: i32,
    pub(crate) height: i32,
    pub(crate) stride: usize,
    pub(crate) format: Format,
    pub(crate) is_bottom_up: bool,
}

impl Drop for Memory {
    fn drop(&mut self) {
        if let Self::Program { base, process } = self
            && *process == process_id()
            && let Err(status) = release(*base)
        {
            tracing::warn!(%status, "failed to release surface");
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RasterOperation(pub(crate) u8);

impl RasterOperation {
    pub(crate) const SOURCE_COPY: Self = Self(0xcc);
    pub(crate) const PATTERN_COPY: Self = Self(0xf0);

    pub(crate) fn from_code(code: u32) -> Self {
        Self((code >> 16) as u8)
    }

    pub(crate) fn uses_source(self) -> bool {
        self.0 >> 2 & 0x33 != self.0 & 0x33
    }

    pub(crate) fn uses_pattern(self) -> bool {
        self.0 >> 4 != self.0 & 0x0f
    }

    pub(crate) fn uses_destination(self) -> bool {
        self.0 >> 1 & 0x55 != self.0 & 0x55
    }

    pub(crate) fn apply(self, pattern: u32, source: u32, destination: u32) -> u32 {
        match self {
            Self::SOURCE_COPY => return source,
            Self::PATTERN_COPY => return pattern,
            _ => {}
        }
        let mut result = 0;
        for index in 0..8 {
            if self.0 & 1 << index == 0 {
                continue;
            }
            let pick = |value: u32, bit: u8| if index & bit != 0 { value } else { !value };
            result |= pick(pattern, 4) & pick(source, 2) & pick(destination, 1);
        }
        result
    }
}

pub(crate) fn from_color_ref(color: u32) -> u32 {
    let [red, green, blue, _] = color.to_le_bytes();
    u32::from_le_bytes([blue, green, red, 0])
}

pub(crate) fn to_color_ref(pixel: u32) -> u32 {
    let [blue, green, red, _] = pixel.to_le_bytes();
    u32::from_le_bytes([red, green, blue, 0])
}

pub(super) fn stride_for(width: i32, bits: u32) -> usize {
    (width as usize * bits as usize).div_ceil(32) * 4
}

impl Surface {
    pub(crate) fn new(width: i32, height: i32, format: Format, is_bottom_up: bool) -> Self {
        let len = stride_for(width, format.bits()) * height as usize;
        let lines = vec![CacheLine::default(); len.div_ceil(size_of::<CacheLine>()).max(1)];
        let memory = Memory::Kernel(lines.into());
        Self::with_memory(memory, (width, height), format, is_bottom_up)
    }

    pub(super) fn fill_rows(&mut self, rows: &[u8]) {
        let len = rows.len().min(self.len);
        let to = self.address() as *mut u8;
        unsafe { std::ptr::copy_nonoverlapping(rows.as_ptr(), to, len) };
    }

    pub(crate) fn for_program(
        width: i32,
        height: i32,
        format: Format,
        is_bottom_up: bool,
    ) -> Result<Self, NtStatus> {
        let len = stride_for(width, format.bits()) * height as usize;
        let memory = Memory::Program {
            base: allocate(len.max(1), Protect::READ_WRITE)?.start,
            process: process_id(),
        };
        Ok(Self::with_memory(
            memory,
            (width, height),
            format,
            is_bottom_up,
        ))
    }

    pub(crate) fn over(
        base: usize,
        width: i32,
        height: i32,
        format: Format,
        is_bottom_up: bool,
    ) -> Self {
        let memory = Memory::Foreign(base);
        Self::with_memory(memory, (width, height), format, is_bottom_up)
    }

    pub(crate) fn in_section(
        part: SectionPart,
        width: i32,
        height: i32,
        format: Format,
        is_bottom_up: bool,
    ) -> Self {
        let memory = Memory::Section(part);
        Self::with_memory(memory, (width, height), format, is_bottom_up)
    }

    fn with_memory(
        memory: Memory,
        (width, height): (i32, i32),
        format: Format,
        is_bottom_up: bool,
    ) -> Self {
        let stride = stride_for(width, format.bits());
        Self {
            memory,
            len: stride * height as usize,
            width,
            height,
            stride,
            format,
            is_bottom_up,
        }
    }

    pub(crate) fn len_for(width: i32, height: i32, format: &Format) -> usize {
        stride_for(width, format.bits()) * height as usize
    }

    pub(super) fn section(&self) -> Option<&SectionPart> {
        match &self.memory {
            Memory::Section(part) => Some(part),
            _ => None,
        }
    }

    pub(crate) fn address(&self) -> u64 {
        self.memory.base() as u64
    }

    pub(crate) fn len(&self) -> usize {
        self.len
    }

    pub(crate) fn bounds(&self) -> Rect {
        Rect::new(0, 0, self.width, self.height)
    }

    pub(crate) fn take_from(&mut self, other: &Self, from: Rect, to: Point) {
        let from = from.intersection(&other.bounds());
        let width = from.width().min(self.width - to.x).max(0) as usize;
        for y in 0..from.height().min(self.height - to.y) {
            let Some(row) = other.row32(from.top + y) else {
                for x in 0..width as i32 {
                    self.write(to.x + x, to.y + y, other.read(from.left + x, from.top + y));
                }
                continue;
            };
            let start = from.left as usize;
            unsafe {
                std::ptr::copy_nonoverlapping(
                    row[start..start + width].as_ptr(),
                    self.row(to.y + y).cast::<u32>().add(to.x as usize),
                    width,
                );
            }
        }
    }

    pub(super) fn row(&self, y: i32) -> *mut u8 {
        let row = if self.is_bottom_up {
            self.height - 1 - y
        } else {
            y
        };
        (self.memory.base() + row as usize * self.stride) as *mut u8
    }

    pub(crate) fn row32(&self, y: i32) -> Option<&[u32]> {
        (self.format == Format::Rgb32 && (0..self.height).contains(&y)).then(|| unsafe {
            std::slice::from_raw_parts(self.row(y).cast::<u32>(), self.width as usize)
        })
    }

    pub(crate) fn read(&self, x: i32, y: i32) -> u32 {
        if !self.bounds().contains(Point { x, y }) {
            return 0;
        }
        let (row, x) = (self.row(y), x as usize);
        unsafe {
            match &self.format {
                Format::Rgb32 => row.cast::<u32>().add(x).read_unaligned(),
                Format::Masked32(masks) => {
                    let value = row.cast::<u32>().add(x).read_unaligned();
                    let [red, green, blue] = masks.map(|mask| channel(value, mask));
                    value & unused_by(*masks) | red << 16 | green << 8 | blue
                }
                Format::Rgb24 => {
                    let at = row.add(x * 3);
                    u32::from_le_bytes([at.read(), at.add(1).read(), at.add(2).read(), 0])
                }
                Format::Rgb16 { has_wide_green } => {
                    let value = u32::from(row.cast::<u16>().add(x).read_unaligned());
                    let widen = |value: u32, bits: u32| value * 255 / ((1 << bits) - 1);
                    let (red, green) = if *has_wide_green {
                        (widen(value >> 11 & 31, 5), widen(value >> 5 & 63, 6))
                    } else {
                        (widen(value >> 10 & 31, 5), widen(value >> 5 & 31, 5))
                    };
                    red << 16 | green << 8 | widen(value & 31, 5)
                }
                Format::Indexed { colors, .. } => {
                    let index = self.index(row, x);
                    colors.get(index).copied().unwrap_or_default()
                }
            }
        }
    }

    unsafe fn index(&self, row: *mut u8, x: usize) -> usize {
        let bits = self.format.bits() as usize;
        let byte = unsafe { row.add(x * bits / 8).read() };
        let shift = 8 - bits - x * bits % 8;
        usize::from(byte >> shift) & ((1 << bits) - 1)
    }

    pub(crate) fn write(&mut self, x: i32, y: i32, pixel: u32) {
        let (row, x) = (self.row(y), x as usize);
        unsafe {
            match &self.format {
                Format::Rgb32 => row.cast::<u32>().add(x).write_unaligned(pixel),
                Format::Masked32(masks) => {
                    let [blue, green, red, _] = pixel.to_le_bytes();
                    let levels = [red, green, blue].into_iter().zip(masks);
                    let value = levels.fold(pixel & unused_by(*masks), |value, (level, mask)| {
                        value | channel_into(level, *mask)
                    });
                    row.cast::<u32>().add(x).write_unaligned(value);
                }
                Format::Rgb24 => {
                    let [blue, green, red, _] = pixel.to_le_bytes();
                    for (offset, value) in [blue, green, red].into_iter().enumerate() {
                        row.add(x * 3 + offset).write(value);
                    }
                }
                Format::Rgb16 { has_wide_green } => {
                    let [blue, green, red, _] = pixel.to_le_bytes().map(u16::from);
                    let value = if *has_wide_green {
                        red >> 3 << 11 | green >> 2 << 5 | blue >> 3
                    } else {
                        red >> 3 << 10 | green >> 3 << 5 | blue >> 3
                    };
                    row.cast::<u16>().add(x).write_unaligned(value);
                }
                Format::Indexed { bits, colors } => {
                    let index = nearest(colors, pixel) as u8;
                    let bits = usize::from(*bits);
                    let at = row.add(x * bits / 8);
                    let shift = 8 - bits - x * bits % 8;
                    let mask = ((1u16 << bits) - 1) as u8;
                    at.write(at.read() & !(mask << shift) | index << shift);
                }
            }
        }
    }

    pub(super) fn overlaps(&self, other: &Self) -> bool {
        let range = |surface: &Self| {
            let start = surface.address();
            start..start + surface.len as u64
        };
        let (own, other) = (range(self), range(other));
        own.start < other.end && other.start < own.end
    }

    #[inline(always)]
    pub(super) fn change_rows(
        &mut self,
        area: &Rect,
        clip: &Region,
        writes: Writes,
        mut change: impl FnMut(Point, &mut [u32]),
    ) {
        let (mut scratch, mut before) = (Vec::new(), Vec::new());
        let stride = (self.stride / size_of::<u32>()) as isize;
        let step = if self.is_bottom_up { -stride } else { stride };
        for part in clip.parts() {
            let part = part.intersection(area).intersection(&self.bounds());
            if part.is_empty() {
                continue;
            }
            if self.format == Format::Rgb32 {
                let first = self.row(part.top).cast::<u32>();
                let mut start = first.wrapping_add(part.left as usize);
                for y in part.top..part.bottom {
                    let row =
                        unsafe { std::slice::from_raw_parts_mut(start, part.width() as usize) };
                    change(Point { x: part.left, y }, row);
                    start = start.wrapping_offset(step);
                }
                continue;
            }
            for y in part.top..part.bottom {
                let at = Point { x: part.left, y };
                scratch.clear();
                scratch.extend((part.left..part.right).map(|x| self.read(x, y)));
                match writes {
                    Writes::All => {
                        change(at, &mut scratch);
                        self.write_row(part.left, y, &scratch);
                    }
                    Writes::Changed => {
                        for pixel in &mut scratch {
                            *pixel |= UNTOUCHED;
                        }
                        before.clone_from(&scratch);
                        change(at, &mut scratch);
                        let pixels = before.iter().zip(&scratch);
                        for (x, (before, pixel)) in (part.left..).zip(pixels) {
                            if before != pixel {
                                self.write(x, y, *pixel);
                            }
                        }
                    }
                }
            }
        }
    }

    pub(crate) fn fill(
        &mut self,
        area: &Rect,
        clip: &Region,
        paint: &Paint,
        operation: RasterOperation,
    ) {
        if let Paint::Solid(color) = paint
            && operation == RasterOperation::PATTERN_COPY
        {
            rikka_simd::dispatch!(Level::detect(), _simd => self.change_rows(
                area,
                clip,
                Writes::All,
                #[inline(always)]
                |_, row| row.fill(*color),
            ));
            return;
        }
        self.change_rows(area, clip, Writes::All, |at, row| match paint {
            Paint::None => {}
            Paint::Solid(color) => rows::combine_alone(operation, *color, row),
            Paint::Pattern { .. } => {
                for (x, pixel) in (at.x..).zip(row) {
                    if let Some(color) = paint.at(x, at.y) {
                        *pixel = operation.apply(color, 0, *pixel);
                    }
                }
            }
        });
    }

    pub(crate) fn copy(
        &mut self,
        area: &Rect,
        clip: &Region,
        paint: &Paint,
        operation: RasterOperation,
        from: impl Fn(i32, i32) -> Option<u32>,
    ) {
        self.change_rows(area, clip, Writes::All, |at, row| {
            for (x, pixel) in (at.x..).zip(row) {
                if let Some(source) = from(x, at.y) {
                    let pattern = paint.at(x, at.y).unwrap_or_default();
                    *pixel = operation.apply(pattern, source, *pixel);
                }
            }
        });
    }

    pub(crate) fn write_row(&mut self, x: i32, y: i32, pixels: &[u32]) {
        if self.format == Format::Rgb32 {
            unsafe {
                std::ptr::copy_nonoverlapping(
                    pixels.as_ptr(),
                    self.row(y).cast::<u32>().add(x as usize),
                    pixels.len(),
                );
            }
            return;
        }
        for (x, pixel) in (x..).zip(pixels) {
            self.write(x, y, *pixel);
        }
    }
}

pub(super) fn nearest(colors: &[u32], pixel: u32) -> usize {
    let wanted = pixel.to_le_bytes();
    let distance = |color: &u32| -> u32 {
        color
            .to_le_bytes()
            .iter()
            .zip(wanted)
            .take(3)
            .map(|(&a, b)| u32::from(a.abs_diff(b)).pow(2))
            .sum()
    };
    colors
        .iter()
        .enumerate()
        .min_by_key(|(_, color)| distance(color))
        .map_or(0, |(index, _)| index)
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Paint {
    None,
    Solid(u32),
    Pattern {
        pixels: Vec<Option<u32>>,
        width: i32,
        height: i32,
        origin: Point,
    },
}

impl Paint {
    pub(super) fn is_everywhere(&self) -> bool {
        match self {
            Self::None => false,
            Self::Solid(_) => true,
            Self::Pattern { pixels, .. } => pixels.iter().all(Option::is_some),
        }
    }

    pub(crate) fn at(&self, x: i32, y: i32) -> Option<u32> {
        match self {
            Self::None => None,
            Self::Solid(color) => Some(*color),
            Self::Pattern {
                pixels,
                width,
                height,
                origin,
            } => {
                let column = (x - origin.x).rem_euclid(*width);
                let row = (y - origin.y).rem_euclid(*height);
                pixels[(row * width + column) as usize]
            }
        }
    }
}
