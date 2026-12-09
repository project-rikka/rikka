use std::collections::BTreeSet;

use animator_sound_editor::{Snap, on_frame};

use crate::support::scene;

#[test]
fn pulls_to_targets_within_reach_and_frames_otherwise() {
    let snap = Snap::new([1.0, 2.5], 0.1);
    assert_eq!(snap.pull(1.06), 1.0);
    assert_eq!(snap.pull(2.42), 2.5);
    assert_eq!(snap.pull(1.71), on_frame(1.71));
    assert_eq!(snap.pull_span(2.45, 1.0), 2.5, "the start snaps");
    let shifted = snap.pull_span(0.04, 0.9);
    assert!(
        (shifted + 0.9 - 1.0).abs() < 1e-9,
        "the end snaps to 1.0, got {shifted}"
    );
    let off = Snap::off();
    assert_eq!(off.pull(1.06), 1.06);
    assert_eq!(off.pull_span(2.45, 1.0), 2.45);
}

#[test]
fn snaps_to_clip_edges_but_not_to_the_moving_clips() {
    let scene = scene();
    let moving = BTreeSet::from([scene.first]);
    let snap = Snap::around(&scene.arrangement, 9.0, &moving, 0.2);
    assert_eq!(snap.pull(4.9), 5.0, "the second clip's start");
    assert_eq!(snap.pull(8.95), 9.0, "the playhead");
    assert_eq!(
        snap.pull(2.95),
        on_frame(2.95),
        "the moving clip's own end is ignored"
    );
}
