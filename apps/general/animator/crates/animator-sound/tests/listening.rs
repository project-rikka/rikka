use animator_prop::Anchor;
use animator_sound::{Listening, Placement, PoseTrack, Poses, Source};
use rikka_model_core::glam::{Mat4, Quat, Vec3};

use crate::support::one_track;

const CLOSE: f32 = 1e-4;

fn head() -> Source {
    Source::Bone(Anchor {
        figure: "Miku".to_owned(),
        bone: "頭".to_owned(),
    })
}

fn camera_at(eye: Vec3, yaw: f32) -> Mat4 {
    Mat4::from_rotation_translation(Quat::from_rotation_y(yaw), eye).inverse()
}

fn assert_near(found: Vec3, expected: Vec3, case: &str) {
    assert!(
        found.distance(expected) < CLOSE,
        "{case}: {found:?} vs {expected:?}"
    );
}

#[test]
fn spatial_sources_are_heard_relative_to_listener() {
    let (mut arrangement, track) = one_track();
    let poses = Poses::new(0.0, camera_at(Vec3::new(0.0, 1.0, 5.0), 0.0)).with_anchor(
        head(),
        Mat4::from_scale_rotation_translation(
            Vec3::splat(3.0),
            Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
            Vec3::new(2.0, 1.5, 0.0),
        ),
    );
    let cases = [
        (
            Source::Free,
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(0.0, 0.0, -5.0),
        ),
        (head(), Vec3::ZERO, Vec3::new(2.0, 0.5, -5.0)),
        (head(), Vec3::new(1.0, 0.0, 0.0), Vec3::new(2.0, 0.5, -6.0)),
        (
            Source::Stage,
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::new(1.0, 0.0, -5.0),
        ),
    ];
    for (source, offset, expected) in cases {
        arrangement
            .set_placement(track, Placement::default().to_spatial(source.clone()))
            .expect("places");
        let mut levels = arrangement.track(track).expect("track").levels_at_time(0.0);
        levels.x = offset.x;
        levels.y = offset.y;
        levels.z = offset.z;
        let heard = arrangement
            .track(track)
            .expect("track")
            .heard_position(&levels, &poses, 0.0)
            .expect("spatial");
        assert_near(heard, expected, &format!("{source:?}"));
    }
    arrangement
        .set_placement(track, Placement::default())
        .expect("stereo");
    let levels = arrangement.track(track).expect("track").levels_at_time(0.0);
    let stereo = arrangement.track(track).expect("track");
    assert_eq!(stereo.heard_position(&levels, &poses, 0.0), None);
}

#[test]
fn listener_turning_moves_sources_around_head() {
    let poses = Poses::new(0.0, camera_at(Vec3::ZERO, std::f32::consts::FRAC_PI_2));
    let ahead = poses
        .listener(0.0)
        .transform_point3(Vec3::new(-1.0, 0.0, 0.0));
    assert_near(ahead, Vec3::new(0.0, 0.0, -1.0), "turned left");
}

#[test]
fn pose_track_interpolates_between_frames() {
    let mut track = PoseTrack::new();
    track.push(
        Poses::new(1.0, camera_at(Vec3::ZERO, 0.0))
            .with_anchor(head(), Mat4::from_translation(Vec3::new(0.0, 0.0, -2.0))),
    );
    track.push(
        Poses::new(2.0, camera_at(Vec3::new(4.0, 0.0, 0.0), 0.0))
            .with_anchor(head(), Mat4::from_translation(Vec3::new(2.0, 0.0, -2.0))),
    );
    let eye =
        |track: &PoseTrack, time: f64| track.listener(time).inverse().transform_point3(Vec3::ZERO);
    let held = |track: &PoseTrack, time: f64| {
        track
            .anchor(&head(), time)
            .expect("anchored")
            .transform_point3(Vec3::ZERO)
    };
    let cases = [
        (0.0, Vec3::ZERO, Vec3::new(0.0, 0.0, -2.0)),
        (1.25, Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.5, 0.0, -2.0)),
        (1.5, Vec3::new(2.0, 0.0, 0.0), Vec3::new(1.0, 0.0, -2.0)),
        (3.0, Vec3::new(4.0, 0.0, 0.0), Vec3::new(2.0, 0.0, -2.0)),
    ];
    for (time, listener, anchor) in cases {
        assert_near(eye(&track, time), listener, &format!("listener at {time}"));
        assert_near(held(&track, time), anchor, &format!("anchor at {time}"));
    }
    assert_eq!(track.anchor(&Source::Stage, 1.5), None);
    track.push(Poses::new(0.5, camera_at(Vec3::new(9.0, 0.0, 0.0), 0.0)));
    assert_near(
        eye(&track, 2.0),
        Vec3::new(9.0, 0.0, 0.0),
        "after a jump back",
    );
}

#[test]
fn arrangement_lists_attached_sources_once() {
    let (mut arrangement, first) = one_track();
    let second = arrangement.add_track("Voice");
    let third = arrangement.add_track("Ambience");
    for (track, source) in [(first, head()), (second, head()), (third, Source::Free)] {
        arrangement
            .set_placement(track, Placement::default().to_spatial(source))
            .expect("places");
    }
    assert_eq!(arrangement.anchors(), vec![head()]);
    assert!(arrangement.is_spatial());
}
