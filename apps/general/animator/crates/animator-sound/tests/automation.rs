use animator_sound::{SoundAutomation, SoundKey, SoundSetting};
use rikka_mmd::VmdCurve;

fn key(setting: SoundSetting, frame: u32, value: f32, curve: VmdCurve) -> SoundKey {
    SoundKey {
        setting,
        frame,
        value,
        curve,
    }
}

#[test]
fn keys_interpolate_along_their_curves() {
    let eased = VmdCurve {
        first: (100, 0),
        second: (127, 27),
    };
    let mut automation = SoundAutomation::default();
    automation.levels.pan = -0.5;
    automation
        .tracks_mut()
        .insert(key(SoundSetting::Volume, 30, -12.0, VmdCurve::LINEAR));
    automation
        .tracks_mut()
        .insert(key(SoundSetting::Volume, 60, 0.0, VmdCurve::LINEAR));
    automation
        .tracks_mut()
        .insert(key(SoundSetting::X, 0, 0.0, VmdCurve::LINEAR));
    automation
        .tracks_mut()
        .insert(key(SoundSetting::X, 30, 4.0, eased));
    let cases = [
        ("holds the first key", 0.0, -12.0, 0.0),
        ("halfway in dB", 1.5, -6.0, 4.0),
        ("holds the last key", 5.0, 0.0, 4.0),
    ];
    for (case, time, volume, x) in cases {
        let levels = automation.levels_at_time(time);
        assert!((levels.volume - volume).abs() < 1e-4, "{case}: {levels:?}");
        assert!((levels.x - x).abs() < 1e-4, "{case}: {levels:?}");
        assert_eq!(levels.pan, -0.5, "{case}: unkeyed settings rest");
    }
    let bent = automation.levels_at_time(0.5).x;
    assert!(
        bent < 1.0,
        "an ease-in curve lags the straight line: {bent}"
    );
    assert_eq!(automation.last_frame(), 60);
}
