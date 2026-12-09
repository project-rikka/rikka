use std::collections::BTreeSet;

use animator_sound::{ClipEdge, ClipMove, SoundEdit, SoundSetting};
use animator_sound_editor::{Grip, Outcome, Snap, Target, VolumeEdit, hit, level_y, toggle_key};
use rikka_model::mmd::VmdCurve;
use rikka_types::Point;

use crate::support::{frame, scene};

const SCROLLED: f32 = 80.0;

#[test]
fn dragging_picked_clips_moves_them_together_across_tracks() {
    let frame = frame();
    let scene = scene();
    let picked = BTreeSet::from([scene.first, scene.second]);
    let quiet = frame.band(0).max_y() - 4.0;
    let press = Point::new(frame.x_of(2.0), quiet);
    let mut grip = Grip::press(&frame, &scene.arrangement, &picked, press, false).expect("grabs");
    let to = Point::new(frame.x_of(3.5), frame.band(1).max_y() - 4.0);
    grip.drag(&frame, &scene.arrangement, to, &Snap::off());
    let Some(Outcome::Sound(SoundEdit::MoveClips(mut moves))) =
        grip.outcome(&frame, &scene.arrangement)
    else {
        panic!("a clip drag moves clips");
    };
    moves.sort_by(|one, two| one.start.total_cmp(&two.start));
    let expected = [(scene.first, 2.5), (scene.second, 6.5)].map(|(clip, start)| ClipMove {
        clip,
        track: scene.voice,
        start,
    });
    for (moved, expected) in moves.iter().zip(expected) {
        assert_eq!(moved.clip, expected.clip);
        assert_eq!(moved.track, expected.track);
        assert!((moved.start - expected.start).abs() < 1e-3, "{moved:?}");
    }
    let back = Point::new(frame.x_of(-10.0), quiet);
    grip.drag(&frame, &scene.arrangement, back, &Snap::off());
    let Some(Outcome::Sound(SoundEdit::MoveClips(moves))) =
        grip.outcome(&frame, &scene.arrangement)
    else {
        panic!("still a move");
    };
    let earliest = moves
        .iter()
        .map(|moved| moved.start)
        .fold(f64::INFINITY, f64::min);
    assert_eq!(earliest, 0.0, "the earliest clip stops at zero");
    assert!(moves.iter().all(|moved| moved.track == scene.music));
}

#[test]
fn a_press_on_an_unpicked_clip_drags_only_that_clip() {
    let frame = frame();
    let scene = scene();
    let picked = BTreeSet::from([scene.second]);
    let quiet = frame.band(0).max_y() - 4.0;
    let mut grip = Grip::press(
        &frame,
        &scene.arrangement,
        &picked,
        Point::new(frame.x_of(2.0), quiet),
        false,
    )
    .expect("grabs");
    grip.drag(
        &frame,
        &scene.arrangement,
        Point::new(frame.x_of(2.5), quiet),
        &Snap::off(),
    );
    let Some(Outcome::Sound(SoundEdit::MoveClips(moves))) =
        grip.outcome(&frame, &scene.arrangement)
    else {
        panic!("a clip drag moves clips");
    };
    assert_eq!(moves.len(), 1);
    assert_eq!(moves[0].clip, scene.first);
}

#[test]
fn edge_fade_and_volume_drags_become_their_edits() {
    let frame = frame();
    let scene = scene();
    let none = BTreeSet::new();
    let quiet = frame.band(0).max_y() - 4.0;
    let first = scene
        .arrangement
        .clip(scene.first)
        .expect("first")
        .1
        .clone();
    let rect = frame.clip(0, &first);
    let snap = Snap::new([], 0.0);

    let mut trim = Grip::press(
        &frame,
        &scene.arrangement,
        &none,
        Point::new(rect.max_x() - 1.0, quiet),
        false,
    )
    .expect("grabs the edge");
    trim.drag(
        &frame,
        &scene.arrangement,
        Point::new(frame.x_of(3.51), quiet),
        &snap,
    );
    assert_eq!(
        trim.outcome(&frame, &scene.arrangement),
        Some(Outcome::Sound(SoundEdit::TrimClip {
            clip: scene.first,
            edge: ClipEdge::End,
            time: 3.5,
        })),
        "the trimmed edge lands on a frame"
    );

    let handle = frame.fade_handle(0, &first, ClipEdge::Start);
    let mut fade =
        Grip::press(&frame, &scene.arrangement, &none, handle, false).expect("grabs the fade");
    fade.drag(
        &frame,
        &scene.arrangement,
        Point::new(frame.x_of(2.0), handle.y),
        &snap,
    );
    let Some(Outcome::Sound(SoundEdit::Fade { clip, edge, fade })) =
        fade.outcome(&frame, &scene.arrangement)
    else {
        panic!("a fade drag sets a fade");
    };
    assert_eq!((clip, edge), (scene.first, ClipEdge::Start));
    assert!((fade.length - 1.0).abs() < 1e-6, "{fade:?}");

    let band = frame.band(0);
    let line = Point::new(frame.x_of(12.0), level_y(band, 0.0));
    assert!(matches!(
        hit(&frame, &scene.arrangement, line),
        Target::Volume { .. }
    ));
    let mut volume =
        Grip::press(&frame, &scene.arrangement, &none, line, false).expect("grabs the line");
    volume.drag(
        &frame,
        &scene.arrangement,
        Point::new(line.x, level_y(band, -6.0)),
        &snap,
    );
    let Some(Outcome::Volume {
        track,
        edit: VolumeEdit::Rest(value),
    }) = volume.outcome(&frame, &scene.arrangement)
    else {
        panic!("an unkeyed line sets the resting volume");
    };
    assert_eq!(track, scene.music);
    assert!((value + 6.0).abs() < 0.05, "{value}");
}

#[test]
fn control_click_adds_and_removes_volume_keys() {
    let frame = frame();
    let mut scene = scene();
    let band = frame.band(0);
    let at = Point::new(frame.x_of(10.0), level_y(band, -3.0));
    let target = Target::Volume {
        track: scene.music,
        time: frame.time_at(at.x),
    };
    let Some(Outcome::Volume { track, edit }) = toggle_key(&scene.arrangement, target, &frame, at)
    else {
        panic!("control-click on the line adds a key");
    };
    let VolumeEdit::Add { frame: key, value } = edit.clone() else {
        panic!("adds, got {edit:?}");
    };
    assert_eq!(key, 300);
    assert!((value + 3.0).abs() < 0.05);
    edit.apply(
        scene.arrangement.automation_mut(track).expect("music"),
        VmdCurve::LINEAR,
    );
    let shown = Point::new(frame.axis.x_of(300.0), level_y(band, value));
    let pressed = hit(&frame, &scene.arrangement, shown);
    assert_eq!(
        toggle_key(&scene.arrangement, pressed, &frame, shown),
        Some(Outcome::Volume {
            track: scene.music,
            edit: VolumeEdit::Remove { frame: 300 },
        })
    );
    let keys = scene
        .arrangement
        .track(scene.music)
        .expect("music")
        .automation()
        .tracks()
        .keys(&SoundSetting::Volume)
        .len();
    assert_eq!(keys, 1);
}

#[test]
fn a_box_picks_the_clips_it_touches() {
    let frame = frame();
    let scene = scene();
    let none = BTreeSet::new();
    let empty = Point::new(frame.x_of(4.0), frame.band(1).max_y() - 2.0);
    let mut grip = Grip::press(&frame, &scene.arrangement, &none, empty, false).expect("boxes");
    grip.drag(
        &frame,
        &scene.arrangement,
        Point::new(frame.x_of(5.5), frame.band(0).max_y() - 2.0),
        &Snap::off(),
    );
    assert_eq!(
        grip.outcome(&frame, &scene.arrangement),
        Some(Outcome::Pick(BTreeSet::from([scene.second])))
    );
}

#[test]
fn drags_keep_their_timeline_anchor_while_the_view_scrolls() {
    let frame = frame();
    let scene = scene();
    let mut scrolled = frame;
    scrolled.axis.scale.set_end(10_000.0);
    scrolled.axis.scale.scroll_by(SCROLLED);
    scrolled.top = 10.0;
    let travelled = scrolled.time_at(0.0) - frame.time_at(0.0);
    assert!(travelled > 0.5, "the view scrolled by {travelled} s");
    let picked = BTreeSet::from([scene.first]);
    let quiet = frame.band(0).max_y() - 4.0;
    let press = Point::new(frame.x_of(2.0), quiet);
    let mut grip = Grip::press(&frame, &scene.arrangement, &picked, press, false).expect("grabs");
    grip.drag(&scrolled, &scene.arrangement, press, &Snap::off());
    let Some(Outcome::Sound(SoundEdit::MoveClips(moves))) =
        grip.outcome(&scrolled, &scene.arrangement)
    else {
        panic!("holding still while the view scrolls moves the clip");
    };
    assert!(
        (moves[0].start - (1.0 + travelled)).abs() < 1e-3,
        "{moves:?}"
    );

    let none = BTreeSet::new();
    let empty = Point::new(frame.x_of(4.0), frame.band(1).max_y() - 2.0);
    let mut grip = Grip::press(&frame, &scene.arrangement, &none, empty, false).expect("boxes");
    grip.drag(&scrolled, &scene.arrangement, empty, &Snap::off());
    let area = grip.area(&scrolled).expect("a box");
    assert!(
        (area.min_x() - (empty.x - SCROLLED)).abs() < 1e-2,
        "{area:?}"
    );
    assert!((area.min_y() - (empty.y - 10.0)).abs() < 1e-2, "{area:?}");
}
