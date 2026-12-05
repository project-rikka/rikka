use crate::bytes::{i32_at, slice_at, u16_at, u32_at};
use crate::error::{Error, Result};
use crate::icons::Rgba;

pub(crate) const MAX_SIDE: u32 = 1024;

const MIN_HEADER: usize = 40;
const BITFIELD_MASKS: usize = 12;
const COMPRESSION_RGB: u32 = 0;
const COMPRESSION_BITFIELDS: u32 = 3;
const PALETTE_ENTRY: usize = 4;
const TRUE_COLOR_DEPTH: u16 = 16;

pub(crate) fn decode(data: &[u8]) -> Result<Rgba> {
    let damaged = || Error::IconImage;
    let header_size = u32_at(data, 0).ok_or_else(damaged)? as usize;
    if header_size < MIN_HEADER || header_size > data.len() {
        return Err(damaged());
    }
    let width = i32_at(data, 4).ok_or_else(damaged)?;
    let raw_height = i32_at(data, 8).ok_or_else(damaged)?;
    let depth = u16_at(data, 14).ok_or_else(damaged)?;
    let compression = u32_at(data, 16).ok_or_else(damaged)?;
    let colors_used = u32_at(data, 32).ok_or_else(damaged)? as usize;
    if width <= 0 || raw_height == 0 {
        return Err(damaged());
    }
    let (width, height) = (width.unsigned_abs(), raw_height.unsigned_abs() / 2);
    if width > MAX_SIDE || height > MAX_SIDE || height == 0 {
        return Err(Error::IconSize { width, height });
    }
    if !matches!(depth, 1 | 4 | 8 | 24 | 32) {
        return Err(Error::IconBitDepth(depth));
    }
    if !matches!(compression, COMPRESSION_RGB | COMPRESSION_BITFIELDS) {
        return Err(damaged());
    }
    let masks = match (compression, header_size == MIN_HEADER) {
        (COMPRESSION_BITFIELDS, true) if depth >= TRUE_COLOR_DEPTH => BITFIELD_MASKS,
        _ => 0,
    };
    let palette_len = match depth {
        1 | 4 | 8 => match colors_used {
            0 => 1usize << depth,
            used => used.min(1usize << depth),
        },
        _ => 0,
    };
    let palette_start = header_size + masks;
    let palette = slice_at(data, palette_start, palette_len * PALETTE_ENTRY).ok_or_else(damaged)?;
    let (width_px, height_px) = (width as usize, height as usize);
    let color_stride = (width_px * usize::from(depth)).div_ceil(32) * 4;
    let mask_stride = width_px.div_ceil(32) * 4;
    let color_start = palette_start + palette.len();
    let colors = slice_at(data, color_start, color_stride * height_px).ok_or_else(damaged)?;
    let mask = slice_at(data, color_start + colors.len(), mask_stride * height_px);
    let bottom_up = raw_height > 0;
    let row_of = |y: usize| if bottom_up { height_px - 1 - y } else { y };
    let transparent = |x: usize, y: usize| {
        mask.is_some_and(|mask| mask[row_of(y) * mask_stride + x / 8] & (0x80 >> (x % 8)) != 0)
    };
    let mut pixels = vec![0u8; width_px * height_px * 4];
    for y in 0..height_px {
        let row = &colors[row_of(y) * color_stride..][..color_stride];
        for x in 0..width_px {
            let [b, g, r, a] = source_pixel(row, x, depth, palette);
            let alpha = if depth == 32 { a } else { 255 };
            let out = (y * width_px + x) * 4;
            pixels[out..out + 4].copy_from_slice(&[r, g, b, alpha]);
        }
    }
    let carries_alpha = depth == 32 && pixels.as_chunks::<4>().0.iter().any(|pixel| pixel[3] != 0);
    for y in 0..height_px {
        for x in 0..width_px {
            let out = (y * width_px + x) * 4 + 3;
            match (carries_alpha, transparent(x, y)) {
                (true, _) => {}
                (false, true) => pixels[out] = 0,
                (false, false) => pixels[out] = 255,
            }
        }
    }
    Ok(Rgba {
        width,
        height,
        pixels,
    })
}

fn source_pixel(row: &[u8], x: usize, depth: u16, palette: &[u8]) -> [u8; 4] {
    let indexed = |index: usize| {
        let at = index * PALETTE_ENTRY;
        match palette.get(at..at + 3) {
            Some(color) => [color[0], color[1], color[2], 255],
            None => [0, 0, 0, 255],
        }
    };
    match depth {
        32 => [row[x * 4], row[x * 4 + 1], row[x * 4 + 2], row[x * 4 + 3]],
        24 => [row[x * 3], row[x * 3 + 1], row[x * 3 + 2], 255],
        8 => indexed(usize::from(row[x])),
        4 => indexed(usize::from((row[x / 2] >> (4 * (1 - x % 2))) & 0x0f)),
        _ => indexed(usize::from((row[x / 8] >> (7 - x % 8)) & 1)),
    }
}
