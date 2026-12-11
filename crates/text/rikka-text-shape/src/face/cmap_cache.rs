use crate::face::atomic_cache::AtomicCache;

const MAPPED: u32 = 1 << 16;

#[derive(Debug)]
pub(crate) struct CmapCache {
    glyphs: AtomicCache,
}

impl CmapCache {
    pub(crate) fn new(glyph_count: u16) -> Self {
        Self {
            glyphs: AtomicCache::for_glyphs(glyph_count),
        }
    }

    #[inline]
    pub(crate) fn get(&self, codepoint: u32) -> Option<Option<u16>> {
        let value = self.glyphs.get(codepoint)?;
        Some((value & MAPPED != 0).then_some(value as u16))
    }

    #[inline]
    pub(crate) fn set(&self, codepoint: u32, glyph: Option<u16>) {
        self.glyphs.set(
            codepoint,
            glyph.map_or(0, |glyph| MAPPED | u32::from(glyph)),
        );
    }
}
