use rikka_text_shape::Feature;

use crate::style::features::enabled;

const TABULAR: Feature = enabled(b"tnum");

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Numerals {
    #[default]
    Normal,
    Tabular,
}

impl Numerals {
    pub(crate) fn features(self) -> &'static [Feature] {
        match self {
            Numerals::Normal => &[],
            Numerals::Tabular => &[TABULAR],
        }
    }
}
