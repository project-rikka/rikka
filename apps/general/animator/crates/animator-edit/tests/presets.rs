use animator_edit::{CurvePreset, EasingPreset};
use rikka_mmd::VmdCurve;

const FITTED: f32 = 0.04;

#[test]
fn penner_presets_follow_their_easing() {
    for preset in EasingPreset::all() {
        let CurvePreset::Penner(easing) = preset.preset else {
            continue;
        };
        let error = (0..=400)
            .map(|step| {
                let x = step as f32 / 400.0;
                (preset.curve.factor(x) - easing.at(f64::from(x)) as f32).abs()
            })
            .fold(0.0, f32::max);
        assert!(error <= FITTED, "{easing:?} misses by {error}");
    }
    assert_eq!(
        EasingPreset::all()[0].curve,
        VmdCurve::LINEAR,
        "linear is MMD's default curve"
    );
}
