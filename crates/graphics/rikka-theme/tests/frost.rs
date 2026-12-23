use rikka_theme::{Theme, ThemeSpec, Translucency, builtin_themes};
use rikka_types::srgb::contrast_ratio;
use rikka_types::{Frost, Lens, LuminanceBound};

use crate::support::for_each_generated;

const BODY_CONTRAST: f32 = 4.5;
const LARGE_CONTRAST: f32 = 3.0;

fn session(blur: f32) -> Translucency {
    Translucency::opaque().with_blur(blur)
}

fn dark() -> ThemeSpec {
    builtin_themes()
        .iter()
        .find(|spec| spec.slug == Theme::DARK_SLUG)
        .cloned()
        .expect("the house dark theme is built in")
}

fn hardest(frost: Frost) -> f32 {
    match frost.bound() {
        LuminanceBound::AtLeast(luminance) | LuminanceBound::AtMost(luminance) => luminance,
    }
}

fn assert_inks_stay_legible(spec: &ThemeSpec) {
    let theme = Theme::from_spec(&spec.clone().frost());
    let solid = theme.opaque_palette();
    let frost = theme
        .translucency()
        .frost()
        .expect("a frost theme declares its material");
    for (name, ink, wanted) in [
        ("text", solid.text, BODY_CONTRAST),
        ("muted text", solid.text_muted, LARGE_CONTRAST),
    ] {
        let wanted = wanted.min(solid.background.contrast_ratio(ink) * 0.7);
        let ratio = contrast_ratio(hardest(frost), ink.relative_luminance());
        assert!(
            ratio >= wanted - 0.01,
            "`{}`: {name} falls to {ratio:.2} over the hardest backdrop, wanted {wanted:.2}",
            spec.slug
        );
    }
}

#[test]
fn text_stays_legible_over_any_backdrop() {
    builtin_themes().iter().for_each(assert_inks_stay_legible);
    for_each_generated(assert_inks_stay_legible);
}

#[test]
fn frost_is_clearer_than_glass_on_every_surface() {
    for spec in builtin_themes() {
        let glass = Theme::from_spec(&spec.clone().glass());
        let frost = Theme::from_spec(&spec.clone().frost()).with_translucency(session(32.0));
        let (clear, veiled) = (frost.palette(), glass.palette());
        for (name, clear, veiled) in [
            ("background", clear.background, veiled.background),
            ("surface", clear.surface, veiled.surface),
            ("field", clear.surface_variant, veiled.surface_variant),
            ("selection", clear.selection, veiled.selection),
        ] {
            assert!(clear.a < veiled.a, "{}: {name}", spec.slug);
        }
        assert!(clear.background.a < clear.surface.a, "{}", spec.slug);
        assert!(clear.surface.a < clear.selection.a, "{}", spec.slug);
        for ink in [clear.text, clear.accent, clear.on_selection] {
            assert_eq!(ink.a, 1.0, "{}: inks stay opaque", spec.slug);
        }
        let translucency = frost.translucency();
        assert_eq!(translucency.blur_radius(), Some(Frost::BLUR_RADIUS));
        assert_eq!(translucency.lens(), None, "frost never refracts");
        assert!(
            translucency
                .pane_lens()
                .is_some_and(|lens| !lens.refracts())
        );
    }
}

#[test]
fn frost_falls_back_to_the_solid_theme_without_blur() {
    let theme = Theme::from_spec(&dark().frost());
    let unblurred = theme.clone().with_translucency(Translucency::opaque());
    assert!(!unblurred.translucency().is_translucent());
    assert_eq!(unblurred.palette(), unblurred.opaque_palette());
    assert_eq!(unblurred.translucency().backdrop_radius(), None);

    let unreaching = theme.with_translucency(session(0.0));
    assert_eq!(
        unreaching.translucency().blur_radius(),
        Some(Frost::BLUR_RADIUS),
        "frost keeps its own reach whatever the glass radius"
    );
}

#[test]
fn glass_and_frost_take_each_others_place() {
    let liquid = dark().frost().liquid();
    assert!(!liquid.frost);
    let theme = Theme::from_spec(&liquid).with_translucency(session(32.0));
    assert_eq!(theme.translucency().frost(), None);
    assert!(theme.translucency().lens().is_some_and(Lens::refracts));
    assert_eq!(theme.translucency().blur_radius(), Some(32.0));

    let frosted = Theme::from_spec(&dark().frost()).with_translucency(session(32.0));
    let glass = frosted.clone().glass().translucency();
    assert_eq!((glass.frost(), glass.pane_lens()), (None, None));
    let liquid = frosted.liquid().translucency();
    assert_eq!(liquid.frost(), None);
    assert!(liquid.pane_lens().is_some_and(Lens::refracts));

    let frost = dark().liquid().frost();
    assert_eq!(frost.lens, None);
    assert!(frost.frost);
}

#[test]
fn frost_survives_the_theme_file() {
    let spec = dark().frost();
    let read = ThemeSpec::from_toml_str(&spec.to_toml()).expect("written theme reads back");
    assert_eq!(read, spec);
}
