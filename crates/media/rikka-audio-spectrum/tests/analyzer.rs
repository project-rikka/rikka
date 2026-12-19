use rikka_audio_spectrum::{Analyzer, Bands, Channels, Frame};

use crate::{RATE, both, tone};

const WINDOW: usize = 8192;

fn heard(bands: Bands, channels: Channels, frames: &[Frame]) -> Vec<f32> {
    let mut analyzer = Analyzer::new(bands, channels, RATE);
    analyzer.hear(frames);
    analyzer.analyse().to_vec()
}

fn band_of(hertz: f32, bands: Bands, count: usize) -> usize {
    let share = (hertz / bands.lowest).ln() / (bands.highest / bands.lowest).ln();
    (share * count as f32).floor() as usize
}

fn loudest(levels: &[f32]) -> usize {
    levels
        .iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| a.total_cmp(b))
        .map(|(index, _)| index)
        .expect("levels")
}

fn noise(frames: usize) -> Vec<Frame> {
    let mut state: u32 = 0x9e37_79b9;
    (0..frames)
        .map(|_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let sample = (state >> 8) as f32 / (1 << 24) as f32 * 2.0 - 1.0;
            [sample * 0.3, sample * 0.3]
        })
        .collect()
}

const WIDE: Bands = Bands {
    count: 32,
    lowest: 40.0,
    highest: 16_000.0,
};

#[test]
fn a_tone_lights_its_own_band() {
    for hertz in [60.0, 440.0, 1_000.0, 5_000.0, 12_000.0] {
        let levels = heard(WIDE, Channels::Mono, &both(tone(hertz, 0.5, 0.0, WINDOW)));
        assert_eq!(
            loudest(&levels),
            band_of(hertz, WIDE, WIDE.count),
            "{hertz} Hz in {levels:?}"
        );
    }
}

#[test]
fn a_full_scale_tone_reads_about_one() {
    let levels = heard(WIDE, Channels::Mono, &both(tone(1_000.0, 1.0, 0.0, WINDOW)));
    let level = levels[band_of(1_000.0, WIDE, WIDE.count)];
    assert!((0.85..=1.1).contains(&level), "{level}");
}

#[test]
fn stereo_mirrors_the_left_channel_beside_the_right() {
    let frames: Vec<Frame> = tone(1_000.0, 0.5, 0.0, WINDOW)
        .map(|left| [left, 0.0])
        .collect();
    let levels = heard(WIDE, Channels::Stereo, &frames);
    let half = WIDE.count / 2;
    assert_eq!(loudest(&levels), half - 1 - band_of(1_000.0, WIDE, half));
    assert!(
        levels[half..].iter().all(|level| *level < 1e-3),
        "{levels:?}"
    );
}

#[test]
fn stereo_band_counts_are_even() {
    let analyzer = Analyzer::new(Bands { count: 7, ..WIDE }, Channels::Stereo, RATE);
    assert_eq!(analyzer.bands().count, 8);
}

#[test]
fn tones_outside_the_range_stay_dark() {
    let bands = Bands {
        count: 24,
        lowest: 200.0,
        highest: 8_000.0,
    };
    let levels = heard(bands, Channels::Mono, &both(tone(50.0, 1.0, 0.0, WINDOW)));
    assert!(levels.iter().all(|level| *level < 0.01), "{levels:?}");
}

#[test]
fn narrow_bass_bands_never_share_a_value() {
    let bands = Bands {
        count: 64,
        lowest: 30.0,
        highest: 300.0,
    };
    let levels = heard(bands, Channels::Mono, &noise(WINDOW));
    for pair in levels.windows(2) {
        assert_ne!(pair[0], pair[1], "{levels:?}");
    }
}
