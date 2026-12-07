use rikka_sound::Volume;

fn close(one: f32, other: f32) -> bool {
    (one - other).abs() < 1e-5
}

#[test]
fn slider_is_cubic_and_keeps_channel_ratios() {
    let halfway = Volume::new(vec![1.0, 1.0], false).at_level(0.5);
    assert!(close(halfway.amplitude(), 0.125));
    assert!(close(halfway.level(), 0.5));

    let moved = Volume::new(vec![0.5, 0.25], false).at_level(1.0);
    assert!(close(moved.amplitude(), 1.0));
    assert!(close(moved.channels()[1], 0.5));

    let silent = Volume::new(vec![0.0, 0.0], false).at_level(0.5);
    assert_eq!(silent.channels(), [0.125, 0.125]);

    assert_eq!(Volume::new(vec![0.0], false).decibels(), None);
    assert!(close(
        Volume::new(vec![0.5], false).decibels().unwrap(),
        -6.0206
    ));
}

#[test]
fn steps_round_to_grid_unmute_upward_and_keep_boost() {
    let quiet = Volume::new(vec![0.537_f32.powi(3)], true);
    let raised = quiet.stepped(1.0, 0.05);
    assert!(close(raised.level(), 0.6));
    assert!(!raised.muted(), "raising unmutes");
    let lowered = quiet.stepped(-1.0, 0.05);
    assert!(close(lowered.level(), 0.5));
    assert!(lowered.muted(), "lowering keeps mute");

    let full = Volume::new(vec![1.0], false);
    assert!(close(full.stepped(1.0, 0.05).level(), 1.0));
    let boosted = Volume::new(vec![1.2_f32.powi(3)], false);
    assert!(close(boosted.stepped(1.0, 0.05).level(), 1.2));
    assert!(close(boosted.stepped(-1.0, 0.05).level(), 1.15));
    assert!(close(
        Volume::new(vec![0.0], false).stepped(-1.0, 0.05).level(),
        0.0
    ));
}
