use rikka_types::{Color, Frost, Lens, LuminanceBound, srgb};

use crate::legibility::Contrast;
use crate::variant::Variant;

const SATURATION: f32 = 1.3;

const HIGHLIGHT: f32 = 0.6;

const KEPT_CONTRAST: f32 = 0.7;

pub(crate) struct Inks {
    pub(crate) text: Color,
    pub(crate) muted: Color,
}

pub(crate) fn material(variant: Variant, ground: Color, inks: &Inks) -> Frost {
    let needs = |ink: Color, contrast: Contrast| {
        let ratio = contrast
            .ratio()
            .min(ground.contrast_ratio(ink) * KEPT_CONTRAST);
        (ink.relative_luminance(), ratio)
    };
    let (text, text_ratio) = needs(inks.text, Contrast::Body);
    let (muted, muted_ratio) = needs(inks.muted, Contrast::Large);
    let bound = match variant {
        Variant::Dark => LuminanceBound::AtMost(
            srgb::darker_by(text, text_ratio).min(srgb::darker_by(muted, muted_ratio)),
        ),
        Variant::Light => LuminanceBound::AtLeast(
            srgb::lighter_by(text, text_ratio).max(srgb::lighter_by(muted, muted_ratio)),
        ),
    };
    Frost::new(bound).with_saturation(SATURATION)
}

pub(crate) fn sheen() -> Lens {
    Lens::flat().with_highlight(HIGHLIGHT)
}
