use std::ops::Range;

use bytemuck::{cast_slice, cast_slice_mut};

use rikka_text_catalog::FaceId;
use rikka_text_font::Synthesis;
use rikka_text_unicode::Level;

use crate::fonts::LocationId;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlyphRun {
    pub face: FaceId,
    pub location: LocationId,
    pub synthesis: Synthesis,
    pub color: bool,
    pub level: Level,
    pub font_size: f32,
    pub(crate) first: u32,
    pub(crate) end: u32,
}

impl GlyphRun {
    #[inline]
    pub fn is_rtl(&self) -> bool {
        self.level.is_rtl()
    }

    #[inline]
    pub fn len(&self) -> usize {
        (self.end - self.first) as usize
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.first == self.end
    }

    #[inline]
    pub(crate) fn glyph_range(&self) -> Range<usize> {
        self.first as usize..self.end as usize
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glyph {
    pub id: u16,
    pub x: f32,
    pub y: f32,
    pub advance: f32,
    pub start: u32,
    pub end: u32,
}

impl Glyph {
    #[inline]
    pub fn cluster(&self) -> Range<usize> {
        self.start as usize..self.end as usize
    }
}

const WORD_COLUMNS: usize = 5;
const IDS_PER_WORD: usize = 2;

#[derive(Clone, Debug, Default)]
pub(crate) struct GlyphStore {
    words: Vec<u32>,
    len: usize,
    room: usize,
}

impl GlyphStore {
    #[inline]
    pub(crate) fn len(&self) -> usize {
        self.len
    }

    pub(crate) fn clear(&mut self) {
        self.words.clear();
        self.len = 0;
        self.room = 0;
    }

    pub(crate) fn begin(&mut self, room: usize) {
        self.words.clear();
        self.words
            .resize(room * WORD_COLUMNS + room.div_ceil(IDS_PER_WORD), 0);
        self.len = 0;
        self.room = room;
    }

    #[inline]
    pub(crate) fn push(&mut self, glyph: Glyph) {
        let (at, room) = (self.len, self.room);
        self.words[at] = glyph.x.to_bits();
        self.words[room + at] = glyph.y.to_bits();
        self.words[2 * room + at] = glyph.advance.to_bits();
        self.words[3 * room + at] = glyph.start;
        self.words[4 * room + at] = glyph.end;
        cast_slice_mut::<u32, u16>(&mut self.words[WORD_COLUMNS * room..])[at] = glyph.id;
        self.len += 1;
    }

    pub(crate) fn slice(&self, range: Range<usize>) -> Glyphs<'_> {
        let room = self.room;
        let column = |index: usize| &self.words[index * room..(index + 1) * room][range.clone()];
        let ids = cast_slice::<u32, u16>(&self.words[WORD_COLUMNS * room..]);
        Glyphs {
            ids: &ids[range.clone()],
            xs: cast_slice(column(0)),
            ys: cast_slice(column(1)),
            advances: cast_slice(column(2)),
            starts: column(3),
            ends: column(4),
        }
    }

    pub(crate) fn heap_bytes(&self) -> usize {
        self.words.capacity() * size_of::<u32>()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Glyphs<'a> {
    pub ids: &'a [u16],
    pub xs: &'a [f32],
    pub ys: &'a [f32],
    pub advances: &'a [f32],
    pub starts: &'a [u32],
    pub ends: &'a [u32],
}

impl<'a> Glyphs<'a> {
    #[inline]
    pub fn len(&self) -> usize {
        self.ids.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    #[inline]
    pub fn get(&self, index: usize) -> Glyph {
        Glyph {
            id: self.ids[index],
            x: self.xs[index],
            y: self.ys[index],
            advance: self.advances[index],
            start: self.starts[index],
            end: self.ends[index],
        }
    }

    pub fn iter(
        &self,
    ) -> impl ExactSizeIterator<Item = Glyph> + DoubleEndedIterator + Clone + use<'a> {
        self.ids
            .iter()
            .zip(self.xs)
            .zip(self.ys)
            .zip(self.advances)
            .zip(self.starts)
            .zip(self.ends)
            .map(|(((((&id, &x), &y), &advance), &start), &end)| Glyph {
                id,
                x,
                y,
                advance,
                start,
                end,
            })
    }
}
