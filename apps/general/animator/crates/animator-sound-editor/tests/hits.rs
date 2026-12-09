use animator_sound::{ClipEdge, SoundKey, SoundSetting};
use animator_sound_editor::{ClipPart, Target, hit, level_y};
use rikka_model::mmd::VmdCurve;
use rikka_types::Point;

use crate::support::{frame, scene};

#[test]
fn presses_find_the_part_under_them() {
    let frame = frame();
    let mut scene = scene();
    let band = frame.band(0);
    let rest = level_y(band, 0.0);
    let quiet = band.max_y() - 4.0;
    let clip = frame.clip(0, scene.arrangement.clip(scene.first).expect("first").1);
    scene
        .arrangement
        .automation_mut(scene.music)
        .expect("music")
        .tracks_mut()
        .insert(SoundKey {
            setting: SoundSetting::Volume,
            frame: 300,
            value: 0.0,
            curve: VmdCurve::LINEAR,
        });
    let key_at = Point::new(frame.axis.x_of(300.0), rest);
    let fade = frame.fade_handle(
        0,
        scene.arrangement.clip(scene.first).expect("first").1,
        ClipEdge::Start,
    );
    let body = |clip| Target::Clip {
        track: scene.music,
        clip,
        part: ClipPart::Body,
    };
    let cases = [
        (
            "clip body",
            Point::new(clip.center().x, quiet),
            body(scene.first),
        ),
        (
            "start edge",
            Point::new(clip.min_x() + 1.0, quiet),
            Target::Clip {
                track: scene.music,
                clip: scene.first,
                part: ClipPart::Edge(ClipEdge::Start),
            },
        ),
        (
            "end edge",
            Point::new(clip.max_x() - 1.0, quiet),
            Target::Clip {
                track: scene.music,
                clip: scene.first,
                part: ClipPart::Edge(ClipEdge::End),
            },
        ),
        (
            "fade handle beats the edge",
            fade,
            Target::Clip {
                track: scene.music,
                clip: scene.first,
                part: ClipPart::Fade(ClipEdge::Start),
            },
        ),
        (
            "volume key",
            key_at,
            Target::VolumeKey {
                track: scene.music,
                frame: 300,
            },
        ),
        (
            "second track lane",
            Point::new(clip.center().x, frame.band(1).max_y() - 2.0),
            Target::Lane {
                track: scene.voice,
                time: frame.time_at(clip.center().x),
            },
        ),
        (
            "below the tracks",
            Point::new(clip.center().x, frame.track(2).center().y),
            Target::Empty,
        ),
        (
            "in the names column",
            Point::new(10.0, quiet),
            Target::Empty,
        ),
    ];
    for (case, at, expected) in cases {
        assert_eq!(hit(&frame, &scene.arrangement, at), expected, "{case}");
    }
    let line = hit(
        &frame,
        &scene.arrangement,
        Point::new(frame.x_of(12.0), rest + 1.0),
    );
    assert!(
        matches!(line, Target::Volume { track, .. } if track == scene.music),
        "the volume line, got {line:?}"
    );
}

#[test]
fn volume_height_round_trips_and_stays_in_range() {
    let frame = frame();
    let band = frame.band(0);
    for volume in [-48.0_f32, -12.0, -6.0, 0.0, 6.0, 12.0] {
        let back = animator_sound_editor::volume_at(band, level_y(band, volume));
        assert!((back - volume).abs() < 0.01, "{volume} came back as {back}");
    }
    assert_eq!(
        animator_sound_editor::volume_at(band, band.max_y() + 50.0),
        -60.0
    );
    assert_eq!(
        animator_sound_editor::volume_at(band, band.min_y() - 50.0),
        12.0
    );
}
