use std::sync::atomic::{AtomicU64, Ordering};

const VALID: u64 = 1 << 63;
const KEY_MASK: u32 = 0x7FFF_FFFF;
const FEWEST_SLOTS: usize = 1024;
const MOST_SLOTS: usize = 8192;

#[derive(Debug)]
pub(crate) struct AtomicCache {
    slots: Box<[AtomicU64]>,
    mask: usize,
}

impl AtomicCache {
    pub(crate) fn for_glyphs(glyph_count: u16) -> Self {
        let count = usize::from(glyph_count)
            .next_power_of_two()
            .clamp(FEWEST_SLOTS, MOST_SLOTS);
        Self {
            slots: (0..count).map(|_| AtomicU64::new(0)).collect(),
            mask: count - 1,
        }
    }

    #[inline]
    pub(crate) fn get(&self, key: u32) -> Option<u32> {
        let entry = self.slots[key as usize & self.mask].load(Ordering::Relaxed);
        (entry & VALID != 0 && (entry >> 32) as u32 & KEY_MASK == key).then_some(entry as u32)
    }

    #[inline]
    pub(crate) fn set(&self, key: u32, value: u32) {
        if key > KEY_MASK {
            return;
        }
        let entry = VALID | u64::from(key) << 32 | u64::from(value);
        self.slots[key as usize & self.mask].store(entry, Ordering::Relaxed);
    }
}
