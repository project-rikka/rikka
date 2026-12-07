use rikka_text_font::Tag;
use rikka_text_shape::Feature;
use smallvec::SmallVec;

use crate::style::{Caps, Numerals};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct Features {
    pub(crate) caps: Caps,
    pub(crate) numerals: Numerals,
}

impl Features {
    pub(crate) fn enabled(self) -> SmallVec<[Feature; 3]> {
        self.caps
            .features()
            .iter()
            .chain(self.numerals.features())
            .copied()
            .collect()
    }
}

pub(crate) const fn enabled(tag: &[u8; 4]) -> Feature {
    Feature {
        tag: Tag::new(tag),
        value: 1,
        start: 0,
        end: u32::MAX,
    }
}
