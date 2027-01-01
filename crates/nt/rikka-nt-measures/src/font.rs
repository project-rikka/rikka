//! What files of fonts say of the letters in them.

/// The sum files of fonts are told apart by in spooled documents.
#[must_use]
pub fn file_sum(data: &[u8]) -> u32 {
    const FACTOR: u32 = 257;
    let (words, rest) = data.as_chunks::<4>();
    let sum = words.iter().fold(0u32, |sum, word| {
        sum.wrapping_mul(FACTOR)
            .wrapping_add(u32::from_le_bytes(*word))
    });
    rest.iter().fold(sum, |sum, byte| {
        sum.wrapping_mul(FACTOR).wrapping_add(u32::from(*byte))
    })
}

/// The pixel formats `GetGlyphOutline` gives the picture of a letter in.
#[derive(Clone, Copy, Debug)]
pub enum GlyphFormat {
    /// A bit per pixel.
    Bitmap,
    /// A byte per pixel, from none up to this level.
    Levels(u32),
}

/// The picture of a letter, `width` by `height` bytes of coverage at the start
/// of `coverage`, as rows of whole 32-bit words. A letter without ink has no
/// bytes.
#[must_use]
pub fn glyph_picture(coverage: &[u8], width: usize, height: usize, format: GlyphFormat) -> Vec<u8> {
    const HALF: u8 = 128;
    if width == 0 {
        return Vec::new();
    }
    let stride = match format {
        GlyphFormat::Bitmap => width.div_ceil(32) * 4,
        GlyphFormat::Levels(_) => width.next_multiple_of(4),
    };
    let mut picture = vec![0; stride * height];
    for (from, to) in coverage
        .chunks_exact(width)
        .zip(picture.chunks_exact_mut(stride))
    {
        match format {
            GlyphFormat::Bitmap => {
                for (x, _) in from.iter().enumerate().filter(|(_, part)| **part >= HALF) {
                    to[x / 8] |= 0x80 >> (x % 8);
                }
            }
            GlyphFormat::Levels(most) => {
                for (to, part) in to.iter_mut().zip(from) {
                    *to = ((u32::from(*part) * most + 127) / 255) as u8;
                }
            }
        }
    }
    picture
}

/// How large a font is realized, for [`extended_metrics`].
#[derive(Clone, Copy, Debug)]
pub struct Slopes {
    /// In pixels.
    pub height: i32,
    pub units_per_em: i32,
    pub dots_per_inch: i32,
    pub kerning_pairs: usize,
}

/// `EXTTEXTMETRIC`, from the bytes of the tables `OS/2` and `post`; numbers
/// they do not have are zero. Lengths are in units of the design.
#[must_use]
pub fn extended_metrics(font: Slopes, os2: &[u8], post: &[u8]) -> [i16; 26] {
    const LEN: i16 = 52;
    const TWENTIETHS_PER_INCH: i32 = 1440;
    const LEAST_SCALE: i16 = 3;
    const MOST_SCALE: i16 = 16_384;
    let word = |table: &[u8], at: usize| {
        let bytes = table.get(at..at + 2);
        bytes.map_or(0, |bytes| i16::from_be_bytes([bytes[0], bytes[1]]))
    };
    let em = font.units_per_em as i16;
    let points = font.height * TWENTIETHS_PER_INCH / font.dots_per_inch.max(1);
    let (sub_size, sub_offset) = (word(os2, 12), word(os2, 16));
    let (super_size, super_offset) = (word(os2, 20), word(os2, 24));
    let (strike_size, strike_at) = (word(os2, 26), word(os2, 28));
    let (small_height, capital_height) = (word(os2, 86), word(os2, 88));
    let (ascent, descent) = (word(os2, 68), word(os2, 70));
    let (slant, line_at, line_width) = (word(post, 4), word(post, 8), word(post, 10));
    [
        LEN,
        points as i16,
        0,
        em,
        LEAST_SCALE,
        MOST_SCALE,
        em,
        capital_height,
        small_height,
        ascent,
        descent.saturating_neg(),
        slant.saturating_mul(10),
        super_offset.saturating_neg(),
        sub_offset,
        super_size,
        sub_size,
        line_at,
        line_width,
        line_at,
        line_at.saturating_sub(line_width.saturating_mul(2)),
        line_width,
        line_width,
        strike_at,
        strike_size,
        font.kerning_pairs.min(i16::MAX as usize) as i16,
        0,
    ]
}
