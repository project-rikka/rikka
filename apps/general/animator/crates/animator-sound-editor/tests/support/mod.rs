use animator_sound::{Arrangement, ClipEdge, ClipId, Fade, FadeShape, SoundClip, TrackId};
use animator_sound_editor::Frame;
use animator_timeline::Geometry;
use rikka_timeline::{TimeScale, ZoomRange};
use rikka_types::Rect;

pub(crate) const PER_FRAME: f64 = 4.0;

pub(crate) struct Scene {
    pub(crate) arrangement: Arrangement,
    pub(crate) music: TrackId,
    pub(crate) voice: TrackId,
    pub(crate) first: ClipId,
    pub(crate) second: ClipId,
}

pub(crate) fn frame() -> Frame {
    let mut scale = TimeScale::new(
        PER_FRAME,
        ZoomRange {
            farthest: 0.05,
            nearest: 48.0,
        },
    );
    scale.set_width(2000.0);
    Frame::new(
        Geometry {
            bounds: Rect::new(0.0, 0.0, 2400.0, 600.0),
            scale,
            top: 0.0,
        },
        0.0,
    )
}

pub(crate) fn scene() -> Scene {
    let mut arrangement = Arrangement::default();
    let music = arrangement.add_track("Music");
    let voice = arrangement.add_track("Voice");
    let first = arrangement
        .place_clip(
            music,
            SoundClip::new("/sound/a.flac", 30.0)
                .with_start(1.0)
                .with_source(0.0, 2.0)
                .with_fade(ClipEdge::Start, Fade::new(0.5, FadeShape::Linear)),
        )
        .expect("places");
    let second = arrangement
        .place_clip(
            music,
            SoundClip::new("/sound/b.flac", 30.0)
                .with_start(5.0)
                .with_source(0.0, 2.0),
        )
        .expect("places");
    Scene {
        arrangement,
        music,
        voice,
        first,
        second,
    }
}
