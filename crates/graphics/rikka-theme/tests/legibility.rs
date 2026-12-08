use rikka_theme::{Contrast, Ground, Polarity, Theme};
use rikka_types::Color;
use rikka_types::srgb::contrast_ratio;

const REACHABLE: [(f32, f32); 5] = [
    (0.0, 0.0),
    (0.0, 0.15),
    (0.18, 0.18),
    (0.6, 1.0),
    (1.0, 1.0),
];

fn hues() -> [Color; 4] {
    let (light, dark) = (
        Theme::light().opaque_palette(),
        Theme::dark().opaque_palette(),
    );
    [light.accent, light.danger, dark.accent, dark.text]
}

#[test]
fn inks_meet_their_contrast_against_every_part_of_the_ground() {
    for (darkest, brightest) in REACHABLE {
        let ground = Ground::new(darkest, brightest);
        let polarity = ground.polarity();
        for contrast in [Contrast::Large, Contrast::Body] {
            for hue in hues() {
                let ink = polarity.ink(hue, ground, contrast).relative_luminance();
                for under in [ground.darkest(), ground.brightest()] {
                    let ratio = contrast_ratio(ink, under);
                    assert!(
                        ratio >= contrast.ratio(),
                        "{ratio:.2} over {ground:?} for {contrast:?} {hue:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn polarity_follows_the_brightness_behind() {
    let cases = [
        ((0.0, 0.0), Polarity::Light),
        ((0.0, 0.15), Polarity::Light),
        ((0.6, 1.0), Polarity::Dark),
        ((1.0, 1.0), Polarity::Dark),
    ];
    for ((darkest, brightest), expected) in cases {
        assert_eq!(Ground::new(darkest, brightest).polarity(), expected);
    }
}

#[test]
fn inks_keep_their_hue_where_contrast_allows() {
    let accent = Theme::light().opaque_palette().accent;
    for ground in [Color::BLACK, Color::WHITE] {
        let ground = Ground::of(ground);
        let ink = ground.polarity().ink(accent, ground, Contrast::Body);
        let [red, green, blue, _] = ink.to_rgba8();
        assert!(red != green || green != blue, "{ink:?} lost its hue");
    }
}

#[test]
fn an_unreachable_contrast_takes_the_extreme_tone() {
    let ground = Ground::new(0.0, 1.0);
    let ink = ground.polarity().ink(
        Theme::dark().opaque_palette().accent,
        ground,
        Contrast::Large,
    );
    assert!(ink.relative_luminance() > 0.99);
}

#[test]
fn a_veil_moves_the_ground_toward_its_colour() {
    let veiled = Ground::of(Color::BLACK).veiled(Color::WHITE.with_alpha(0.5));
    assert!((veiled.darkest() - 0.5).abs() < 1e-4);
    assert!((veiled.brightest() - 0.5).abs() < 1e-4);
}
