use rikka_theme::{Contrast, Ground, Theme};
use rikka_types::Color;

const GLASS: f32 = 0.14;
const GLASS_EDGE: f32 = 0.22;
const RING: f32 = 0.32;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Inks {
    pub(crate) display: Color,
    pub(crate) glyph: Color,
    pub(crate) typed: Color,
    pub(crate) hint: Color,
    pub(crate) soft: Color,
    pub(crate) warning: Color,
    pub(crate) glass: Color,
    pub(crate) glass_edge: Color,
    pub(crate) ring: Color,
}

impl Inks {
    pub(crate) fn over(theme: &Theme, ground: Ground) -> Inks {
        let palette = theme.opaque_palette();
        let polarity = ground.polarity();
        let display = polarity.ink(palette.accent, ground, Contrast::Large);
        let glass = display.with_alpha(GLASS);
        let glazed = ground.veiled(glass);
        Inks {
            display,
            glyph: polarity.ink(palette.accent, glazed, Contrast::Large),
            typed: polarity.ink(palette.accent, glazed, Contrast::Body),
            hint: polarity.ink(palette.text, glazed, Contrast::Body),
            soft: polarity.ink(palette.text, ground, Contrast::Body),
            warning: polarity.ink(palette.danger, ground, Contrast::Body),
            glass,
            glass_edge: display.with_alpha(GLASS_EDGE),
            ring: display.with_alpha(RING),
        }
    }
}
