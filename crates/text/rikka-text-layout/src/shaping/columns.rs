use std::ops::Range;

use bytemuck::{cast_slice, cast_slice_mut};

pub(crate) mod flag {
    pub(crate) const UNSAFE_TO_BREAK: u8 = 1;
    pub(crate) const WHITESPACE: u8 = 2;
    pub(crate) const TAB: u8 = 4;
    pub(crate) const SEPARATOR: u8 = 8;
    pub(crate) const WORD_SEPARATOR: u8 = 16;
    pub(crate) const LINE_BREAK: u8 = 32;
}

const WORD_COLUMNS: usize = 5;
const IDS_PER_WORD: usize = 2;
const FLAGS_PER_WORD: usize = 4;

#[derive(Clone, Copy, Debug)]
pub(crate) struct ShapedColumns<'a> {
    pub(crate) ids: &'a [u16],
    pub(crate) advances: &'a [f32],
    pub(crate) x_offsets: &'a [f32],
    pub(crate) y_offsets: &'a [f32],
    pub(crate) clusters: &'a [u32],
    pub(crate) cluster_ends: &'a [u32],
    pub(crate) flags: &'a [u8],
}

impl ShapedColumns<'_> {
    #[inline]
    pub(crate) fn len(&self) -> usize {
        self.ids.len()
    }

    pub(crate) fn first_at_or_after(&self, glyphs: Range<usize>, offset: u32) -> usize {
        glyphs.start + self.clusters[glyphs].partition_point(|&cluster| cluster < offset)
    }

    pub(crate) fn safe_before(&self, index: usize) -> bool {
        self.flags[index] & flag::UNSAFE_TO_BREAK == 0
    }

    #[inline]
    pub(crate) fn ends_spaced_cluster(&self, index: usize) -> bool {
        let cluster = self.clusters[index];
        self.cluster_ends[index] > cluster
            && self.flags[index] & flag::LINE_BREAK == 0
            && self
                .clusters
                .get(index + 1)
                .is_none_or(|&next| next != cluster)
            && self.advances_in_cluster_ending_at(index)
    }

    fn advances_in_cluster_ending_at(&self, index: usize) -> bool {
        let cluster = self.clusters[index];
        self.flags[index] & flag::TAB != 0
            || (0..=index)
                .rev()
                .take_while(|&at| self.clusters[at] == cluster)
                .any(|at| self.advances[at] != 0.0)
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct ShapedGlyph {
    pub(crate) id: u16,
    pub(crate) advance: f32,
    pub(crate) x_offset: f32,
    pub(crate) y_offset: f32,
    pub(crate) cluster: u32,
    pub(crate) cluster_end: u32,
    pub(crate) flags: u8,
}

#[derive(Debug, Default)]
pub(crate) struct GlyphColumns {
    ids: Vec<u16>,
    advances: Vec<f32>,
    x_offsets: Vec<f32>,
    y_offsets: Vec<f32>,
    clusters: Vec<u32>,
    cluster_ends: Vec<u32>,
    flags: Vec<u8>,
}

impl GlyphColumns {
    #[inline]
    pub(crate) fn len(&self) -> usize {
        self.ids.len()
    }

    pub(crate) fn columns(&self) -> ShapedColumns<'_> {
        ShapedColumns {
            ids: &self.ids,
            advances: &self.advances,
            x_offsets: &self.x_offsets,
            y_offsets: &self.y_offsets,
            clusters: &self.clusters,
            cluster_ends: &self.cluster_ends,
            flags: &self.flags,
        }
    }

    pub(crate) fn has_flag(&self, wanted: u8) -> bool {
        self.flags.iter().any(|flags| flags & wanted != 0)
    }

    pub(crate) fn reserve(&mut self, additional: usize) {
        self.ids.reserve(additional);
        self.advances.reserve(additional);
        self.x_offsets.reserve(additional);
        self.y_offsets.reserve(additional);
        self.clusters.reserve(additional);
        self.cluster_ends.reserve(additional);
        self.flags.reserve(additional);
    }

    #[inline]
    pub(crate) fn push(&mut self, glyph: ShapedGlyph) {
        self.ids.push(glyph.id);
        self.advances.push(glyph.advance);
        self.x_offsets.push(glyph.x_offset);
        self.y_offsets.push(glyph.y_offset);
        self.clusters.push(glyph.cluster);
        self.cluster_ends.push(glyph.cluster_end);
        self.flags.push(glyph.flags);
    }

    pub(crate) fn cluster_ends_mut(&mut self) -> (&[u32], &mut [u32]) {
        (&self.clusters, &mut self.cluster_ends)
    }

    pub(crate) fn clear(&mut self) {
        self.truncate(0);
    }

    pub(crate) fn truncate(&mut self, len: usize) {
        self.ids.truncate(len);
        self.advances.truncate(len);
        self.x_offsets.truncate(len);
        self.y_offsets.truncate(len);
        self.clusters.truncate(len);
        self.cluster_ends.truncate(len);
        self.flags.truncate(len);
    }
}

#[derive(Debug, Default)]
pub(crate) struct PackedColumns {
    words: Box<[u32]>,
    len: usize,
}

impl PackedColumns {
    pub(crate) fn new(glyphs: &GlyphColumns) -> Self {
        let len = glyphs.len();
        let total = len * WORD_COLUMNS + len.div_ceil(IDS_PER_WORD) + len.div_ceil(FLAGS_PER_WORD);
        let mut words: Vec<u32> = Vec::with_capacity(total);
        words.extend_from_slice(cast_slice(&glyphs.advances));
        words.extend_from_slice(cast_slice(&glyphs.x_offsets));
        words.extend_from_slice(cast_slice(&glyphs.y_offsets));
        words.extend_from_slice(&glyphs.clusters);
        words.extend_from_slice(&glyphs.cluster_ends);
        words.resize(total, 0);
        let (ids, flags) = words[len * WORD_COLUMNS..].split_at_mut(len.div_ceil(IDS_PER_WORD));
        cast_slice_mut::<u32, u16>(ids)[..len].copy_from_slice(&glyphs.ids);
        cast_slice_mut::<u32, u8>(flags)[..len].copy_from_slice(&glyphs.flags);
        Self {
            words: words.into_boxed_slice(),
            len,
        }
    }

    #[inline]
    pub(crate) fn len(&self) -> usize {
        self.len
    }

    #[inline]
    pub(crate) fn columns(&self) -> ShapedColumns<'_> {
        let len = self.len;
        let (advances, rest) = self.words.split_at(len);
        let (x_offsets, rest) = rest.split_at(len);
        let (y_offsets, rest) = rest.split_at(len);
        let (clusters, rest) = rest.split_at(len);
        let (cluster_ends, rest) = rest.split_at(len);
        let (ids, flags) = rest.split_at(len.div_ceil(IDS_PER_WORD));
        ShapedColumns {
            ids: &cast_slice::<u32, u16>(ids)[..len],
            advances: cast_slice(advances),
            x_offsets: cast_slice(x_offsets),
            y_offsets: cast_slice(y_offsets),
            clusters,
            cluster_ends,
            flags: &cast_slice::<u32, u8>(flags)[..len],
        }
    }

    pub(crate) fn heap_bytes(&self) -> usize {
        self.words.len() * size_of::<u32>()
    }
}
