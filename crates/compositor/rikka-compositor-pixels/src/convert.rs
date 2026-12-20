use rikka_compositor_geometry::{Buffer, Rect};
use rikka_compositor_types::Fourcc;
use rikka_simd::prelude::*;

use crate::error::{Error, Result};

pub const SHM_FORMATS: [Fourcc; 11] = [
    Fourcc::ABGR8888,
    Fourcc::XBGR8888,
    Fourcc::ARGB8888,
    Fourcc::XRGB8888,
    Fourcc::ABGR2101010,
    Fourcc::XBGR2101010,
    Fourcc::ARGB2101010,
    Fourcc::XRGB2101010,
    Fourcc::ABGR16161616F,
    Fourcc::XBGR16161616F,
    Fourcc::RGB565,
];

const OPAQUE_ALPHA: u32 = 0xff00_0000;

const HALF_TO_SINGLE_SCALE: f32 = f32::from_bits(0x7780_0000);

const HALF_MAGNITUDE: u32 = 0x7fff;

const HALF_INFINITY: u32 = 0x7c00;

#[derive(Clone, Copy)]
enum Layout {
    Bytes { swap_red_blue: bool },
    Ten { red_high: bool },
    Half,
    Rgb565,
}

#[derive(Clone, Copy)]
struct Packing {
    layout: Layout,
    opaque: bool,
    texel_bytes: usize,
}

#[derive(Clone, Copy)]
struct Source<'a> {
    pixels: &'a [u8],
    stride: usize,
    top: usize,
    first: usize,
    row_bytes: usize,
}

fn packing(format: Fourcc) -> Option<Packing> {
    let (layout, opaque, texel_bytes) = match format {
        Fourcc::ABGR8888 => (
            Layout::Bytes {
                swap_red_blue: false,
            },
            false,
            4,
        ),
        Fourcc::XBGR8888 => (
            Layout::Bytes {
                swap_red_blue: false,
            },
            true,
            4,
        ),
        Fourcc::ARGB8888 => (
            Layout::Bytes {
                swap_red_blue: true,
            },
            false,
            4,
        ),
        Fourcc::XRGB8888 => (
            Layout::Bytes {
                swap_red_blue: true,
            },
            true,
            4,
        ),
        Fourcc::ABGR2101010 => (Layout::Ten { red_high: false }, false, 4),
        Fourcc::XBGR2101010 => (Layout::Ten { red_high: false }, true, 4),
        Fourcc::ARGB2101010 => (Layout::Ten { red_high: true }, false, 4),
        Fourcc::XRGB2101010 => (Layout::Ten { red_high: true }, true, 4),
        Fourcc::ABGR16161616F => (Layout::Half, false, 8),
        Fourcc::XBGR16161616F => (Layout::Half, true, 8),
        Fourcc::RGB565 => (Layout::Rgb565, true, 2),
        _ => return None,
    };
    Some(Packing {
        layout,
        opaque,
        texel_bytes,
    })
}

pub fn area_to_rgba(
    pixels: &[u8],
    format: Fourcc,
    stride: usize,
    area: Rect<i32, Buffer>,
) -> Result<Vec<u8>> {
    let packing = packing(format).ok_or(Error::UnsupportedFormat(format))?;
    let corner = |value: i32| usize::try_from(value).map_err(|_| Error::OutOfBounds);
    let (left, top) = (corner(area.loc.x)?, corner(area.loc.y)?);
    let (width, height) = (corner(area.size.w)?, corner(area.size.h)?);
    let row_bytes = width * packing.texel_bytes;
    let first = left * packing.texel_bytes;
    let need = match height {
        0 => 0,
        height => (top + height - 1) * stride + first + row_bytes,
    };
    if stride < first + row_bytes || pixels.len() < need {
        return Err(Error::OutOfBounds);
    }
    let mut out = vec![0u8; width * height * 4];
    if out.is_empty() {
        return Ok(out);
    }
    let source = Source {
        pixels,
        stride,
        top,
        first,
        row_bytes,
    };
    dispatch!(Level::detect(), simd => convert_rows(simd, packing, source, &mut out));
    Ok(out)
}

#[inline(always)]
fn convert_rows<S: Simd>(simd: S, packing: Packing, source: Source<'_>, out: &mut [u8]) {
    let out_row = source.row_bytes / packing.texel_bytes * 4;
    for (row, to) in out.chunks_exact_mut(out_row).enumerate() {
        let start = (source.top + row) * source.stride + source.first;
        convert_row(
            simd,
            packing,
            &source.pixels[start..start + source.row_bytes],
            to,
        );
    }
}

#[inline(always)]
fn convert_row<S: Simd>(simd: S, packing: Packing, from: &[u8], to: &mut [u8]) {
    let opaque = packing.opaque;
    let done = match packing.layout {
        Layout::Bytes {
            swap_red_blue: false,
        } if !opaque => {
            to.copy_from_slice(from);
            return;
        }
        Layout::Bytes { swap_red_blue } => bytes_lanes(simd, swap_red_blue, opaque, from, to),
        Layout::Ten { red_high } => ten_lanes(simd, red_high, opaque, from, to),
        Layout::Half => half_lanes(simd, opaque, from, to),
        Layout::Rgb565 => rgb565_lanes(simd, from, to),
    };
    let texels = to.as_chunks_mut::<4>().0;
    for (texel, source) in texels[done..]
        .iter_mut()
        .zip(from.chunks_exact(packing.texel_bytes).skip(done))
    {
        *texel = scalar_texel(packing, source);
    }
}

#[inline(always)]
fn words<S: Simd>(bytes: &[u8]) -> S::U32s {
    S::U8s::load(bytes).reinterpret()
}

#[inline(always)]
fn store_words<S: Simd>(words: S::U32s, bytes: &mut [u8]) {
    words.reinterpret::<S::U8s>().store(bytes);
}

#[inline(always)]
fn alpha_fill<S: Simd>(opaque: bool) -> S::U32s {
    S::U32s::splat(if opaque { OPAQUE_ALPHA } else { 0 })
}

#[inline(always)]
fn bytes_lanes<S: Simd>(
    _: S,
    swap_red_blue: bool,
    opaque: bool,
    from: &[u8],
    to: &mut [u8],
) -> usize {
    let block = S::U8s::LANES;
    let alpha = alpha_fill::<S>(opaque);
    let (green_alpha, low_byte) = (S::U32s::splat(0xff00_ff00), S::U32s::splat(0xff));
    let mut done = 0;
    for (source, target) in from.chunks_exact(block).zip(to.chunks_exact_mut(block)) {
        let word = words::<S>(source);
        let word = match swap_red_blue {
            true => (word & green_alpha) | ((word >> 16) & low_byte) | ((word & low_byte) << 16),
            false => word,
        };
        store_words::<S>(word | alpha, target);
        done += S::U32s::LANES;
    }
    done
}

#[inline(always)]
fn ten_to_byte<S: Simd>(value: S::U32s) -> S::U32s {
    let scaled = (value << 8) - value + S::U32s::splat(511);
    (scaled + (scaled >> 10) + S::U32s::splat(1)) >> 10
}

#[inline(always)]
fn ten_lanes<S: Simd>(_: S, red_high: bool, opaque: bool, from: &[u8], to: &mut [u8]) -> usize {
    let block = S::U8s::LANES;
    let mask = S::U32s::splat(0x3ff);
    let mut done = 0;
    for (source, target) in from.chunks_exact(block).zip(to.chunks_exact_mut(block)) {
        let word = words::<S>(source);
        let low = ten_to_byte::<S>(word & mask);
        let green = ten_to_byte::<S>((word >> 10) & mask);
        let high = ten_to_byte::<S>((word >> 20) & mask);
        let (red, blue) = match red_high {
            true => (high, low),
            false => (low, high),
        };
        let alpha = match opaque {
            true => S::U32s::splat(OPAQUE_ALPHA),
            false => ((word >> 30) * S::U32s::splat(85)) << 24,
        };
        store_words::<S>(red | (green << 8) | (blue << 16) | alpha, target);
        done += S::U32s::LANES;
    }
    done
}

#[inline(always)]
fn half_to_byte<S: Simd>(half: S::U32s) -> S::U32s {
    let magnitude = half & S::U32s::splat(HALF_MAGNITUDE);
    let sign = (half & S::U32s::splat(0x8000)) << 16;
    let value = S::F32s::from_bits((magnitude << 13) | sign) * S::F32s::splat(HALF_TO_SINGLE_SCALE);
    let scaled = value.clamp(S::F32s::splat(0.0), S::F32s::splat(1.0)) * S::F32s::splat(255.0);
    let whole = scaled.trunc();
    let rounded = S::F32s::select(
        (scaled - whole).simd_ge(S::F32s::splat(0.5)),
        whole + S::F32s::splat(1.0),
        whole,
    );
    let byte = rounded.to_int_trunc().reinterpret::<S::U32s>();
    let nan = magnitude.simd_gt(S::U32s::splat(HALF_INFINITY));
    S::U32s::select(nan, S::U32s::splat(0), byte)
}

#[inline(always)]
fn half_pairs<S: Simd>(word: S::U32s) -> S::U32s {
    half_to_byte::<S>(word & S::U32s::splat(0xffff)) | (half_to_byte::<S>(word >> 16) << 8)
}

#[inline(always)]
fn half_lanes<S: Simd>(_: S, opaque: bool, from: &[u8], to: &mut [u8]) -> usize {
    let block = S::U8s::LANES;
    let alpha = alpha_fill::<S>(opaque);
    let mut done = 0;
    for (source, target) in from.chunks_exact(block * 2).zip(to.chunks_exact_mut(block)) {
        let (first, second) = source.split_at(block);
        let (even, odd) =
            half_pairs::<S>(words::<S>(first)).deinterleave(half_pairs::<S>(words::<S>(second)));
        store_words::<S>(even | (odd << 16) | alpha, target);
        done += S::U32s::LANES;
    }
    done
}

#[inline(always)]
fn five_to_byte<S: Simd>(value: S::U32s) -> S::U32s {
    (((value << 8) - value + S::U32s::splat(15)) * S::U32s::splat(8457)) >> 18
}

#[inline(always)]
fn six_to_byte<S: Simd>(value: S::U32s) -> S::U32s {
    (((value << 8) - value + S::U32s::splat(31)) * S::U32s::splat(16645)) >> 20
}

#[inline(always)]
fn rgb565_texels<S: Simd>(texel: S::U32s) -> S::U32s {
    let red = five_to_byte::<S>(texel >> 11);
    let green = six_to_byte::<S>((texel >> 5) & S::U32s::splat(0x3f));
    let blue = five_to_byte::<S>(texel & S::U32s::splat(0x1f));
    red | (green << 8) | (blue << 16) | S::U32s::splat(OPAQUE_ALPHA)
}

#[inline(always)]
fn rgb565_lanes<S: Simd>(_: S, from: &[u8], to: &mut [u8]) -> usize {
    let block = S::U8s::LANES;
    let mut done = 0;
    for (source, target) in from.chunks_exact(block).zip(to.chunks_exact_mut(block * 2)) {
        let word = words::<S>(source);
        let even = rgb565_texels::<S>(word & S::U32s::splat(0xffff));
        let odd = rgb565_texels::<S>(word >> 16);
        let (first, second) = even.interleave(odd);
        let (low, high) = target.split_at_mut(block);
        store_words::<S>(first, low);
        store_words::<S>(second, high);
        done += S::U32s::LANES * 2;
    }
    done
}

#[inline(always)]
fn scalar_texel(packing: Packing, source: &[u8]) -> [u8; 4] {
    let [red, green, blue, alpha] = match packing.layout {
        Layout::Bytes { swap_red_blue } => match swap_red_blue {
            true => [source[2], source[1], source[0], source[3]],
            false => [source[0], source[1], source[2], source[3]],
        },
        Layout::Ten { red_high } => {
            let word = u32::from_le_bytes([source[0], source[1], source[2], source[3]]);
            let channel = |shift: u32| ten_bit_to_u8((word >> shift) & 0x3ff);
            let (red, blue) = match red_high {
                true => (channel(20), channel(0)),
                false => (channel(0), channel(20)),
            };
            [red, channel(10), blue, ((word >> 30) as u8) * 85]
        }
        Layout::Half => {
            let channel = |at: usize| {
                unit_to_u8(half_to_f32(u16::from_le_bytes([
                    source[at],
                    source[at + 1],
                ])))
            };
            [channel(0), channel(2), channel(4), channel(6)]
        }
        Layout::Rgb565 => {
            let word = u32::from(u16::from_le_bytes([source[0], source[1]]));
            let scale = |value: u32, most: u32| ((value * 255 + most / 2) / most) as u8;
            [
                scale(word >> 11, 31),
                scale((word >> 5) & 0x3f, 63),
                scale(word & 0x1f, 31),
                u8::MAX,
            ]
        }
    };
    [
        red,
        green,
        blue,
        if packing.opaque { u8::MAX } else { alpha },
    ]
}

fn ten_bit_to_u8(value: u32) -> u8 {
    ((value * 255 + 511) / 1023) as u8
}

fn half_to_f32(half: u16) -> f32 {
    let sign = u32::from(half >> 15) << 31;
    let exponent = u32::from(half >> 10) & 0x1f;
    let fraction = u32::from(half) & 0x3ff;
    let magnitude = match (exponent, fraction) {
        (0, 0) => 0,
        (0, fraction) => {
            let shift = fraction.leading_zeros() - 21;
            ((113 - shift) << 23) | (((fraction << shift) & 0x3ff) << 13)
        }
        (0x1f, fraction) => 0x7f80_0000 | (fraction << 13),
        (exponent, fraction) => ((exponent + 112) << 23) | (fraction << 13),
    };
    f32::from_bits(sign | magnitude)
}

fn unit_to_u8(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}
