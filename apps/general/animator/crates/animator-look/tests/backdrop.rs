use std::time::Duration;

use animator_look::world::{Backdrop, BackdropVideo, Choice, PlainBackdrop};
use rikka_renderer_3d::PictureFit;
use rikka_renderer_3d::glam::{Vec2, Vec3};
use rikka_shader_graph::SocketValue;

use crate::support::{wired, world_of};

fn video(start: f32, speed: f32, looped: bool) -> BackdropVideo {
    BackdropVideo {
        file: "clip.mp4".into(),
        fit: PictureFit::Fill,
        start,
        speed,
        looped,
    }
}

#[test]
fn backdrop_video_sockets_reach_the_world() {
    let world = world_of(&wired(&[(
        "world.backdrop",
        vec![
            ("color", SocketValue::from([0.1, 0.2, 0.3])),
            ("video", "/videos/sea.webm".into()),
            ("fit", (PictureFit::Stretch.index() as f32).into()),
            ("start", 45.0.into()),
            ("speed", 1.5.into()),
            ("loop", 0.0.into()),
        ],
    )]));
    let expected = Backdrop::Plain(PlainBackdrop {
        color: Vec3::new(0.1, 0.2, 0.3),
        video: Some(BackdropVideo {
            file: "/videos/sea.webm".into(),
            fit: PictureFit::Stretch,
            start: 45.0,
            speed: 1.5,
            looped: false,
        }),
    });
    assert_eq!(world.backdrop, Some(expected));
    assert!(world.backdrop_video().is_some());
    let plain = world_of(&wired(&[("world.backdrop", Vec::new())]));
    assert_eq!(plain.backdrop_video(), None);
}

#[test]
fn backdrop_video_follows_timeline() {
    let length = Some(Duration::from_secs(4));
    let seconds = |time: Option<Duration>| time.map(|time| time.as_secs_f32());
    let cases = [
        (video(30.0, 1.0, true), 0.5, length, None),
        (video(30.0, 1.0, true), 1.0, length, Some(0.0)),
        (video(30.0, 1.0, true), 3.5, length, Some(2.5)),
        (video(30.0, 1.0, true), 6.0, length, Some(1.0)),
        (video(30.0, 1.0, false), 6.0, length, Some(4.0)),
        (video(0.0, 2.0, false), 1.5, length, Some(3.0)),
        (video(0.0, 0.0, true), 9.0, length, Some(0.0)),
        (video(-60.0, 1.0, true), 0.0, length, Some(2.0)),
        (video(0.0, 1.0, true), 7.0, None, Some(7.0)),
    ];
    for (shown, at, duration, expected) in cases {
        let found = seconds(shown.time_at(at, duration));
        let near = match (found, expected) {
            (Some(found), Some(expected)) => (found - expected).abs() < 1e-4,
            (found, expected) => found == expected,
        };
        assert!(
            near,
            "{shown:?} at {at}s: {found:?} instead of {expected:?}"
        );
    }
}

#[test]
fn picture_fit_spans() {
    let square = Vec2::new(512.0, 512.0);
    let wide = Vec2::new(1920.0, 1080.0);
    let cases = [
        (PictureFit::Fill, wide, square, Vec2::new(0.5625, 1.0)),
        (PictureFit::Fit, wide, square, Vec2::new(1.0, 1.0 / 0.5625)),
        (PictureFit::Fill, square, wide, Vec2::new(1.0, 0.5625)),
        (PictureFit::Fit, square, wide, Vec2::new(1.0 / 0.5625, 1.0)),
        (PictureFit::Stretch, wide, square, Vec2::ONE),
        (PictureFit::Fill, wide, wide, Vec2::ONE),
        (PictureFit::Fit, Vec2::ZERO, wide, Vec2::ONE),
    ];
    for (fit, picture, frame, expected) in cases {
        let found = fit.scale(picture, frame);
        assert!(
            found.distance(expected) < 1e-4,
            "{fit:?} {picture} in {frame}: {found}"
        );
    }
}
