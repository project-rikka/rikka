use half::f16;

use crate::codecs::{Limits, Probe, Reader, damaged, plausible, unsupported};
use crate::color_type::ColorType;
use crate::error::Result;
use crate::format::Format;
use crate::pixels::Pixels;
use crate::raster::Image;

const MAGIC: &[u8; 4] = b"DDS ";
const HEADER_SIZE: u32 = 124;
const PIXEL_FORMAT_SIZE: u32 = 32;
const ALPHA_PIXELS: u32 = 0x1;
const ALPHA_ONLY: u32 = 0x2;
const FOUR_CC: u32 = 0x4;
const PALETTED: u32 = 0x20;
const RGB: u32 = 0x40;
const LUMINANCE: u32 = 0x2_0000;
const BUMP_LUMINANCE: u32 = 0x4_0000;
const BUMP: u32 = 0x8_0000;
const EXTENDED: &[u8; 4] = b"DX10";
const BLOCK: usize = 4;
const PALETTE_ENTRIES: usize = 256;
const MOST_EXPANSION: usize = 8;
const PAIR_BYTES: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Blocks {
    Bc1,
    Bc2,
    Bc3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Number {
    Unorm16,
    Snorm16,
    Half,
    Float,
}

impl Number {
    fn bytes(self) -> usize {
        match self {
            Self::Unorm16 | Self::Snorm16 | Self::Half => 2,
            Self::Float => 4,
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Channel {
    Full,
    Unsigned(u32),
    Signed(u32),
    SphereDepth,
}

#[derive(Clone, Copy, Debug)]
struct Pairs {
    own: [usize; 2],
    shared: [usize; 2],
    is_video: bool,
}

impl Pairs {
    const YUY2: Self = Self {
        own: [0, 2],
        shared: [1, 3],
        is_video: true,
    };
    const UYVY: Self = Self {
        own: [1, 3],
        shared: [0, 2],
        is_video: true,
    };
    const GREEN_FIRST: Self = Self {
        is_video: false,
        ..Self::YUY2
    };
    const GREEN_LAST: Self = Self {
        is_video: false,
        ..Self::UYVY
    };

    fn texel(self, pair: &[u8; PAIR_BYTES], second: usize) -> [u8; 3] {
        let own = pair[self.own[second]];
        let [first, last] = self.shared.map(|at| pair[at]);
        match self.is_video {
            true => video_color(own, first, last),
            false => [first, own, last],
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Encoding {
    Blocks(Blocks),
    Masked {
        bytes: usize,
        masks: [u32; 4],
    },
    Gray {
        bytes: usize,
        masks: [u32; 2],
    },
    Alpha,
    Paletted {
        alpha: bool,
    },
    Numbers {
        number: Number,
        channels: usize,
    },
    Offsets {
        bytes: usize,
        channels: [Channel; 4],
    },
    Pairs(Pairs),
}

const U8V8: Encoding = Encoding::Offsets {
    bytes: 2,
    channels: [
        Channel::Signed(0xFF),
        Channel::Signed(0xFF00),
        Channel::Full,
        Channel::Full,
    ],
};
const U8V8_SPHERE: Encoding = Encoding::Offsets {
    bytes: 2,
    channels: [
        Channel::Signed(0xFF),
        Channel::Signed(0xFF00),
        Channel::SphereDepth,
        Channel::Full,
    ],
};
const U16V16: Encoding = Encoding::Offsets {
    bytes: 4,
    channels: [
        Channel::Signed(0xFFFF),
        Channel::Signed(0xFFFF_0000),
        Channel::Full,
        Channel::Full,
    ],
};
const U8V8W8Q8: Encoding = Encoding::Offsets {
    bytes: 4,
    channels: [
        Channel::Signed(0xFF),
        Channel::Signed(0xFF00),
        Channel::Signed(0xFF_0000),
        Channel::Signed(0xFF00_0000),
    ],
};
const U10V10W10A2: Encoding = Encoding::Offsets {
    bytes: 4,
    channels: [
        Channel::Signed(0x3FF),
        Channel::Signed(0xF_FC00),
        Channel::Signed(0x3FF0_0000),
        Channel::Unsigned(0xC000_0000),
    ],
};
const U8V8L8X8: Encoding = Encoding::Offsets {
    bytes: 4,
    channels: [
        Channel::Signed(0xFF),
        Channel::Signed(0xFF00),
        Channel::Full,
        Channel::Unsigned(0xFF_0000),
    ],
};
const U5V5L6: Encoding = Encoding::Offsets {
    bytes: 2,
    channels: [
        Channel::Signed(0x1F),
        Channel::Signed(0x3E0),
        Channel::Full,
        Channel::Unsigned(0xFC00),
    ],
};
const U16V16W16Q16: Encoding = Encoding::Numbers {
    number: Number::Snorm16,
    channels: 4,
};

fn bumped(bits: u32, masks: [u32; 4]) -> Option<Encoding> {
    Some(match (bits, masks) {
        (16, [0xFF, 0xFF00, ..]) => U8V8,
        (32, [0xFFFF, 0xFFFF_0000, ..]) => U16V16,
        (32, [0xFF, 0xFF00, ..]) => U8V8W8Q8,
        (32, [0x3FF0_0000, 0xF_FC00, 0x3FF, _] | [0x3FF, 0xF_FC00, 0x3FF0_0000, _]) => U10V10W10A2,
        _ => return None,
    })
}

fn bumped_luminance(bits: u32, masks: [u32; 4]) -> Option<Encoding> {
    Some(match (bits, masks) {
        (32, [0xFF, 0xFF00, 0xFF_0000, _]) => U8V8L8X8,
        (16, [0x1F, 0x3E0, 0xFC00, _]) => U5V5L6,
        _ => return None,
    })
}

#[derive(Clone, Copy, Debug)]
struct Header {
    width: u32,
    height: u32,
    encoding: Encoding,
}

fn numbered(code: u32) -> Option<Encoding> {
    let (number, channels) = match code {
        110 => return Some(U16V16W16Q16),
        117 => return Some(U8V8_SPHERE),
        36 => (Number::Unorm16, 4),
        111 => (Number::Half, 1),
        112 => (Number::Half, 2),
        113 => (Number::Half, 4),
        114 => (Number::Float, 1),
        115 => (Number::Float, 2),
        116 => (Number::Float, 4),
        _ => return None,
    };
    Some(Encoding::Numbers { number, channels })
}

fn extended(code: u32) -> Option<Encoding> {
    Some(match code {
        70..=72 => Encoding::Blocks(Blocks::Bc1),
        73..=75 => Encoding::Blocks(Blocks::Bc2),
        76..=78 => Encoding::Blocks(Blocks::Bc3),
        27..=29 => Encoding::Masked {
            bytes: 4,
            masks: [0xFF, 0xFF00, 0xFF_0000, 0xFF00_0000],
        },
        87 | 90 | 91 => Encoding::Masked {
            bytes: 4,
            masks: [0xFF_0000, 0xFF00, 0xFF, 0xFF00_0000],
        },
        88 | 92 | 93 => Encoding::Masked {
            bytes: 4,
            masks: [0xFF_0000, 0xFF00, 0xFF, 0],
        },
        13 => U16V16W16Q16,
        31 => U8V8W8Q8,
        37 => U16V16,
        51 => U8V8,
        68 => Encoding::Pairs(Pairs::GREEN_LAST),
        69 => Encoding::Pairs(Pairs::GREEN_FIRST),
        107 => Encoding::Pairs(Pairs::YUY2),
        _ => return None,
    })
}

impl Header {
    fn read(reader: &mut Reader<'_>) -> Result<Header> {
        let invalid = || damaged(Format::Dds, "invalid header");
        if reader.take(MAGIC.len())? != MAGIC {
            return Err(damaged(Format::Dds, "missing signature"));
        }
        if reader.u32_le()? != HEADER_SIZE {
            return Err(invalid());
        }
        reader.skip(4)?;
        let height = reader.u32_le()?;
        let width = reader.u32_le()?;
        reader.skip(4 * 14)?;
        if reader.u32_le()? != PIXEL_FORMAT_SIZE {
            return Err(invalid());
        }
        let flags = reader.u32_le()?;
        let four_cc: [u8; 4] = reader.array()?;
        let bits = reader.u32_le()?;
        let mut masks = [0u32; 4];
        for mask in &mut masks {
            *mask = reader.u32_le()?;
        }
        reader.skip(4 * 5)?;
        let has_alpha = flags & ALPHA_PIXELS != 0;
        if !has_alpha {
            masks[3] = 0;
        }
        let bytes = bits as usize / 8;
        let index_bits = if has_alpha { 16 } else { 8 };
        let encoding = if flags & FOUR_CC != 0 {
            match &four_cc {
                b"DXT1" => Some(Encoding::Blocks(Blocks::Bc1)),
                b"DXT2" | b"DXT3" => Some(Encoding::Blocks(Blocks::Bc2)),
                b"DXT4" | b"DXT5" => Some(Encoding::Blocks(Blocks::Bc3)),
                b"YUY2" => Some(Encoding::Pairs(Pairs::YUY2)),
                b"UYVY" => Some(Encoding::Pairs(Pairs::UYVY)),
                b"RGBG" => Some(Encoding::Pairs(Pairs::GREEN_FIRST)),
                b"GRGB" => Some(Encoding::Pairs(Pairs::GREEN_LAST)),
                EXTENDED => {
                    let format = reader.u32_le()?;
                    reader.skip(4 * 4)?;
                    extended(format)
                }
                code => numbered(u32::from_le_bytes(*code)),
            }
        } else if flags & RGB != 0 && matches!(bits, 8 | 16 | 24 | 32) {
            Some(Encoding::Masked { bytes, masks })
        } else if flags & PALETTED != 0 && bits == index_bits {
            Some(Encoding::Paletted { alpha: has_alpha })
        } else if flags & LUMINANCE != 0 && matches!(bits, 8 | 16) {
            Some(match (bits, masks[0], masks[3]) {
                (_, 0, _) | (8, 0xFF, 1..) => Encoding::Gray {
                    bytes: if has_alpha { 2 } else { bytes },
                    masks: match (has_alpha, bits) {
                        (true, _) => [0xFF, 0xFF00],
                        (false, 8) => [0xFF, 0],
                        (false, _) => [0xFFFF, 0],
                    },
                },
                (_, gray, alpha) => Encoding::Gray {
                    bytes,
                    masks: [gray, alpha],
                },
            })
        } else if flags & ALPHA_ONLY != 0 && bits == 8 {
            Some(Encoding::Alpha)
        } else if flags & BUMP != 0 {
            bumped(bits, masks)
        } else if flags & BUMP_LUMINANCE != 0 {
            bumped_luminance(bits, masks)
        } else {
            None
        };
        Ok(Header {
            width,
            height,
            encoding: encoding.ok_or_else(|| unsupported(Format::Dds, "pixel format"))?,
        })
    }

    fn probe(&self) -> Probe {
        let color = match self.encoding {
            Encoding::Blocks(_)
            | Encoding::Alpha
            | Encoding::Paletted { .. }
            | Encoding::Offsets { .. } => ColorType::Rgba8,
            Encoding::Pairs(_) => ColorType::Rgb8,
            Encoding::Masked { masks, .. } if masks[3] != 0 => ColorType::Rgba8,
            Encoding::Masked { .. } => ColorType::Rgb8,
            Encoding::Gray {
                masks: [_, alpha], ..
            } if alpha != 0 => ColorType::La8,
            Encoding::Gray { .. } => ColorType::L8,
            Encoding::Numbers {
                number: Number::Unorm16 | Number::Snorm16,
                ..
            } => ColorType::Rgba16,
            Encoding::Numbers { .. } => ColorType::Rgba32F,
        };
        Probe {
            width: self.width,
            height: self.height,
            color,
        }
    }
}

pub(crate) fn probe(data: &[u8]) -> Result<Probe> {
    Ok(Header::read(&mut Reader::new(Format::Dds, data))?.probe())
}

#[inline]
fn expand_565(packed: u16) -> [u8; 3] {
    let red = (packed >> 11) & 0x1F;
    let green = (packed >> 5) & 0x3F;
    let blue = packed & 0x1F;
    [
        (red << 3 | red >> 2) as u8,
        (green << 2 | green >> 4) as u8,
        (blue << 3 | blue >> 2) as u8,
    ]
}

fn color_block(block: &[u8; 8], punch_through: bool) -> [[u8; 4]; 16] {
    let first = u16::from_le_bytes([block[0], block[1]]);
    let second = u16::from_le_bytes([block[2], block[3]]);
    let (near, far) = (expand_565(first), expand_565(second));
    let mix = |near_weight: u16, far_weight: u16| -> [u8; 4] {
        let total = near_weight + far_weight;
        let [red, green, blue] = [0, 1, 2].map(|channel| {
            ((u16::from(near[channel]) * near_weight + u16::from(far[channel]) * far_weight)
                / total) as u8
        });
        [red, green, blue, 255]
    };
    let palette = if first > second || !punch_through {
        [mix(1, 0), mix(0, 1), mix(2, 1), mix(1, 2)]
    } else {
        [mix(1, 0), mix(0, 1), mix(1, 1), [0; 4]]
    };
    let selectors = u32::from_le_bytes([block[4], block[5], block[6], block[7]]);
    std::array::from_fn(|texel| palette[(selectors >> (texel * 2) & 3) as usize])
}

fn alpha_block(block: &[u8; 8], blocks: Blocks) -> [u8; 16] {
    let bits = u64::from_le_bytes(*block);
    if blocks == Blocks::Bc2 {
        return std::array::from_fn(|texel| ((bits >> (texel * 4) & 0xF) as u8) * 17);
    }
    let (first, second) = (u16::from(block[0]), u16::from(block[1]));
    let mut ramp = [block[0], block[1], 0, 0, 0, 0, 0, 255];
    let steps: u16 = if first > second { 7 } else { 5 };
    for step in 1..steps {
        ramp[usize::from(step) + 1] = (((steps - step) * first + step * second) / steps) as u8;
    }
    let selectors = bits >> 16;
    std::array::from_fn(|texel| ramp[(selectors >> (texel * 3) & 7) as usize])
}

fn decode_blocks(source: &[u8], blocks: Blocks, columns: usize, rows: usize, out: &mut [u8]) {
    let across = columns.div_ceil(BLOCK);
    let stored = block_bytes(blocks);
    for (index, block) in source.chunks_exact(stored).enumerate() {
        let (alpha, colors) = block.split_at(stored - 8);
        let colors: &[u8; 8] = colors.try_into().unwrap_or(&[0; 8]);
        let mut texels = color_block(colors, blocks == Blocks::Bc1);
        if let Ok(alpha) = alpha.try_into() {
            for (texel, alpha) in texels.iter_mut().zip(alpha_block(alpha, blocks)) {
                texel[3] = alpha;
            }
        }
        let (left, top) = (index % across * BLOCK, index / across * BLOCK);
        for y in 0..BLOCK.min(rows - top) {
            for x in 0..BLOCK.min(columns - left) {
                let at = ((top + y) * columns + left + x) * 4;
                out[at..at + 4].copy_from_slice(&texels[y * BLOCK + x]);
            }
        }
    }
}

fn block_bytes(blocks: Blocks) -> usize {
    match blocks {
        Blocks::Bc1 => 8,
        Blocks::Bc2 | Blocks::Bc3 => 16,
    }
}

#[derive(Clone, Copy)]
struct Field {
    mask: u32,
    shift: u32,
    most: u32,
}

impl Field {
    fn new(mask: u32) -> Field {
        let shift = mask.trailing_zeros() % 32;
        Field {
            mask,
            shift,
            most: mask >> shift,
        }
    }

    #[inline]
    fn read(self, word: u32) -> u8 {
        if self.most == 0 {
            return 255;
        }
        let value = u64::from((word & self.mask) >> self.shift);
        (value * 255 / u64::from(self.most)) as u8
    }

    #[inline]
    fn read_signed(self, word: u32) -> f32 {
        let highest = i64::from(self.most >> 1);
        let stored = i64::from((word & self.mask) >> self.shift);
        let value = match stored > highest {
            true => stored - i64::from(self.most) - 1,
            false => stored,
        };
        value.max(-highest) as f32 / highest as f32
    }
}

#[inline]
fn word(texel: &[u8]) -> u32 {
    let mut word = [0u8; 4];
    word[..texel.len()].copy_from_slice(texel);
    u32::from_le_bytes(word)
}

fn centred_byte(value: f32) -> u8 {
    ((value + 1.0) * 0.5 * 255.0 + 0.5) as u8
}

fn centred_short(value: i16) -> u16 {
    let steps = i32::from(value.max(-i16::MAX)) + i32::from(i16::MAX);
    ((steps as u32 * u32::from(u16::MAX) + u32::from(i16::MAX as u16)) / 65_534) as u16
}

fn decode_offsets(source: &[u8], bytes: usize, channels: [Channel; 4], out: &mut [u8]) {
    let read = channels.map(|channel| {
        let field = match channel {
            Channel::Unsigned(mask) | Channel::Signed(mask) => Field::new(mask),
            Channel::Full | Channel::SphereDepth => Field::new(0),
        };
        (channel, field)
    });
    let [(_, u), (_, v), ..] = read;
    for (target, texel) in out
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(source.chunks_exact(bytes))
    {
        let word = word(texel);
        *target = read.map(|(channel, field)| match channel {
            Channel::Full | Channel::Unsigned(_) => field.read(word),
            Channel::Signed(_) => centred_byte(field.read_signed(word)),
            Channel::SphereDepth => {
                let (u, v) = (u.read_signed(word), v.read_signed(word));
                centred_byte((1.0 - u * u - v * v).max(0.0).sqrt())
            }
        });
    }
}

fn video_color(luma: u8, blue_difference: u8, red_difference: u8) -> [u8; 3] {
    let light = 298 * (i32::from(luma) - 16) + 128;
    let blue = i32::from(blue_difference) - 128;
    let red = i32::from(red_difference) - 128;
    [
        light + 409 * red,
        light - 100 * blue - 208 * red,
        light + 516 * blue,
    ]
    .map(|scaled| (scaled >> 8).clamp(0, 255) as u8)
}

fn decode_pairs(source: &[u8], pairs: Pairs, columns: usize, out: &mut [u8]) {
    let stored = columns.div_ceil(2) * PAIR_BYTES;
    for (row, source) in out
        .chunks_exact_mut(columns * 3)
        .zip(source.chunks_exact(stored))
    {
        let texels = row.as_chunks_mut::<3>().0;
        for (texels, pair) in texels.chunks_mut(2).zip(source.as_chunks().0) {
            for (second, texel) in texels.iter_mut().enumerate() {
                *texel = pairs.texel(pair, second);
            }
        }
    }
}

fn decode_masked(source: &[u8], bytes: usize, masks: &[u32], out: &mut [u8]) {
    let fields: Vec<Field> = masks.iter().copied().map(Field::new).collect();
    for (target, texel) in out
        .chunks_exact_mut(fields.len())
        .zip(source.chunks_exact(bytes))
    {
        let word = word(texel);
        for (value, field) in target.iter_mut().zip(&fields) {
            *value = field.read(word);
        }
    }
}

fn decode_paletted(source: &[u8], entries: &[[u8; 4]], stored: usize, out: &mut [u8]) {
    for (target, texel) in out
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(source.chunks_exact(stored))
    {
        *target = entries[usize::from(texel[0])];
        if let Some(&alpha) = texel.get(1) {
            target[3] = alpha;
        }
    }
}

fn decode_numbers<T: Copy>(
    source: &[u8],
    number: Number,
    channels: usize,
    full: T,
    read: impl Fn(&[u8]) -> T,
) -> Vec<T> {
    let bytes = number.bytes();
    let mut out = Vec::with_capacity(source.len() / bytes / channels * 4);
    for texel in source.chunks_exact(bytes * channels) {
        let stored = texel.chunks_exact(bytes).map(&read);
        out.extend(stored.chain(std::iter::repeat_n(full, 4 - channels)));
    }
    out
}

pub(crate) fn decode(data: &[u8], limits: &Limits) -> Result<Image> {
    let mut reader = Reader::new(Format::Dds, data);
    let header = Header::read(&mut reader)?;
    let Probe {
        width,
        height,
        color,
    } = header.probe();
    let bytes = limits.admit(width, height, color)?;
    plausible(Format::Dds, bytes, data.len(), MOST_EXPANSION)?;
    let (columns, rows) = (width as usize, height as usize);
    let count = columns * rows;
    let filled = |fill: &dyn Fn(&mut [u8])| {
        let mut out = vec![0u8; bytes];
        fill(&mut out);
        Pixels::U8(out)
    };
    let channels = usize::from(color.channel_count());
    let pixels = match header.encoding {
        Encoding::Blocks(blocks) => {
            let count = columns.div_ceil(BLOCK) * rows.div_ceil(BLOCK);
            let source = reader.take(count * block_bytes(blocks))?;
            filled(&|out| decode_blocks(source, blocks, columns, rows, out))
        }
        Encoding::Masked { bytes, masks } => {
            let source = reader.take(count * bytes)?;
            filled(&|out| decode_masked(source, bytes, &masks[..channels], out))
        }
        Encoding::Gray { bytes, masks } => {
            let source = reader.take(count * bytes)?;
            filled(&|out| decode_masked(source, bytes, &masks[..channels], out))
        }
        Encoding::Offsets { bytes, channels } => {
            let source = reader.take(count * bytes)?;
            filled(&|out| decode_offsets(source, bytes, channels, out))
        }
        Encoding::Pairs(pairs) => {
            let source = reader.take(columns.div_ceil(2) * PAIR_BYTES * rows)?;
            filled(&|out| decode_pairs(source, pairs, columns, out))
        }
        Encoding::Alpha => {
            let source = reader.take(count)?;
            filled(&|out| decode_masked(source, 1, &[0, 0, 0, 0xFF], out))
        }
        Encoding::Paletted { alpha } => {
            let (entries, _) = reader.take(PALETTE_ENTRIES * 4)?.as_chunks::<4>();
            let stored = if alpha { 2 } else { 1 };
            let source = reader.take(count * stored)?;
            filled(&|out| decode_paletted(source, entries, stored, out))
        }
        Encoding::Numbers { number, channels } => {
            let source = reader.take(count * number.bytes() * channels)?;
            match number {
                Number::Unorm16 => Pixels::U16(decode_numbers(
                    source,
                    number,
                    channels,
                    u16::MAX,
                    |bytes| u16::from_le_bytes([bytes[0], bytes[1]]),
                )),
                Number::Snorm16 => Pixels::U16(decode_numbers(
                    source,
                    number,
                    channels,
                    u16::MAX,
                    |bytes| centred_short(i16::from_le_bytes([bytes[0], bytes[1]])),
                )),
                Number::Half => {
                    Pixels::F32(decode_numbers(source, number, channels, 1.0, |bytes| {
                        f16::from_le_bytes([bytes[0], bytes[1]]).to_f32()
                    }))
                }
                Number::Float => {
                    Pixels::F32(decode_numbers(source, number, channels, 1.0, |bytes| {
                        f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
                    }))
                }
            }
        }
    };
    Ok(Image::from_pixels(width, height, color, pixels))
}
