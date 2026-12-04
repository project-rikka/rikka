use rikka_color_formats::Rgb;
use rikka_test_property::check;

const UNIT: std::ops::RangeInclusive<f64> = 0.0..=1.0;
const SLACK: f64 = 1.0e-9;
const COLOURS: u32 = 1 << 24;

fn every_colour(check: impl Fn(Rgb) + Sync) {
    let threads = std::thread::available_parallelism().map_or(1, |count| count.get()) as u32;
    let share = COLOURS.div_ceil(threads);
    std::thread::scope(|scope| {
        for part in 0..threads {
            let check = &check;
            scope.spawn(move || {
                for bits in part * share..((part + 1) * share).min(COLOURS) {
                    check(Rgb::new((bits >> 16) as u8, (bits >> 8) as u8, bits as u8));
                }
            });
        }
    });
}

fn in_unit(value: f64) -> bool {
    (-SLACK..=1.0 + SLACK).contains(&value)
}

#[test]
fn every_colour_survives_truncating_hsv_and_stays_in_the_cylinder_ranges() {
    every_colour(|rgb| {
        let hsv = rgb.hsv();
        let back = hsv.rgb();
        for (channel, original) in [(back.r, rgb.r), (back.g, rgb.g), (back.b, rgb.b)] {
            assert!(
                channel == original || channel + 1 == original,
                "{rgb} came back as {back} through {hsv:?}"
            );
        }
        assert!((0.0..360.0).contains(&hsv.hue), "{rgb} {hsv:?}");
        let hsl = rgb.hsl();
        assert!(
            in_unit(hsl.saturation) && UNIT.contains(&hsl.lightness),
            "{rgb} {hsl:?}"
        );
        let hsi = rgb.hsi();
        assert!(
            in_unit(hsi.saturation) && UNIT.contains(&hsi.intensity),
            "{rgb} {hsi:?}"
        );
        let hwb = rgb.hwb();
        assert!(
            hwb.whiteness + hwb.blackness <= 1.0 + SLACK,
            "{rgb} {hwb:?}"
        );
        let cmyk = rgb.cmyk();
        assert!(
            [cmyk.cyan, cmyk.magenta, cmyk.yellow, cmyk.black]
                .into_iter()
                .all(in_unit),
            "{rgb} {cmyk:?}"
        );
    });
}

#[test]
fn hex_round_trips_and_perceptual_spaces_stay_in_range() {
    check(
        |source| Rgb::new(source.int(..), source.int(..), source.int(..)),
        |rgb| {
            assert_eq!(rgb.to_string().parse::<Rgb>().ok(), Some(rgb));
            let lab = rgb.lab();
            assert!(
                (-SLACK..=100.0 + 1.0e-6).contains(&lab.lightness),
                "{rgb} {lab:?}"
            );
            let oklch = rgb.oklch();
            assert!(
                oklch.chroma >= 0.0 && (0.0..360.0).contains(&oklch.hue),
                "{rgb} {oklch:?}"
            );
            assert!(
                (-SLACK..=1.0 + 1.0e-6).contains(&oklch.lightness),
                "{rgb} {oklch:?}"
            );
            let level = rgb.r.max(rgb.g).max(rgb.b);
            let grey = Rgb::new(level, level, level);
            if level < u8::MAX {
                let lighter = Rgb::new(level + 1, level + 1, level + 1);
                assert!(lighter.lab().lightness > grey.lab().lightness);
                assert!(lighter.oklch().lightness > grey.oklch().lightness);
            }
        },
    );
}
