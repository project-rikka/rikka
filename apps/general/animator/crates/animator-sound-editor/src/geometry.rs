use animator_sound::{
    Arrangement, ClipEdge, SoundClip, SoundSetting, TrackId, amplitude, decibels,
};
use animator_timeline::Geometry;
use rikka_model::mmd::FRAMES_PER_SECOND;
use rikka_types::{Point, Rect};

pub const TRACK_HEIGHT: f32 = 88.0;
pub(crate) const CLIP_INSET: f32 = 4.0;
pub(crate) const TITLE_STRIP: f32 = 15.0;
pub(crate) const EDGE_REACH: f32 = 5.0;
pub(crate) const FADE_REACH: f32 = 6.0;
pub(crate) const KEY_REACH: f32 = 6.0;
pub(crate) const LINE_REACH: f32 = 4.0;
pub(crate) const FADE_INSET: f32 = 3.0;

const LOUDEST: f32 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub axis: Geometry,
    pub top: f32,
}

impl Frame {
    #[must_use]
    pub fn new(axis: Geometry, top: f32) -> Self {
        Self { axis, top }
    }

    #[must_use]
    pub fn lanes(&self) -> Rect {
        self.axis.keys()
    }

    #[must_use]
    pub fn x_of(&self, time: f64) -> f32 {
        self.axis.x_of((time * f64::from(FRAMES_PER_SECOND)) as f32)
    }

    #[must_use]
    pub fn time_at(&self, x: f32) -> f64 {
        f64::from(self.axis.frame_at(x)) / f64::from(FRAMES_PER_SECOND)
    }

    #[must_use]
    pub fn seconds_per_pixel(&self) -> f64 {
        1.0 / (f64::from(self.axis.zoom()) * f64::from(FRAMES_PER_SECOND))
    }

    #[must_use]
    pub fn depth_at(&self, y: f32) -> f32 {
        y - self.lanes().y() + self.top
    }

    #[must_use]
    pub fn y_at_depth(&self, depth: f32) -> f32 {
        depth + self.lanes().y() - self.top
    }

    #[must_use]
    pub fn track_top(&self, index: usize) -> f32 {
        self.lanes().y() + index as f32 * TRACK_HEIGHT - self.top
    }

    #[must_use]
    pub fn track(&self, index: usize) -> Rect {
        let lanes = self.lanes();
        Rect::new(
            lanes.x(),
            self.track_top(index),
            lanes.width(),
            TRACK_HEIGHT,
        )
    }

    #[must_use]
    pub fn track_at(&self, y: f32, count: usize) -> Option<usize> {
        let offset = y - self.lanes().y() + self.top;
        if offset < 0.0 {
            return None;
        }
        let index = (offset / TRACK_HEIGHT) as usize;
        (index < count).then_some(index)
    }

    #[must_use]
    pub fn nearest_track(&self, y: f32, count: usize) -> usize {
        let offset = y - self.lanes().y() + self.top;
        ((offset / TRACK_HEIGHT).floor().max(0.0) as usize).min(count.saturating_sub(1))
    }

    #[must_use]
    pub fn body(&self, index: usize) -> Rect {
        let track = self.track(index);
        Rect::new(
            track.x(),
            track.y() + CLIP_INSET,
            track.width(),
            (track.height() - CLIP_INSET * 2.0).max(0.0),
        )
    }

    #[must_use]
    pub fn band(&self, index: usize) -> Rect {
        let body = self.body(index);
        Rect::new(
            body.x(),
            body.y() + TITLE_STRIP,
            body.width(),
            (body.height() - TITLE_STRIP).max(0.0),
        )
    }

    #[must_use]
    pub fn clip(&self, index: usize, clip: &SoundClip) -> Rect {
        let body = self.body(index);
        let start = self.x_of(clip.start());
        let end = self.x_of(clip.end());
        Rect::new(start, body.y(), (end - start).max(1.0), body.height())
    }

    #[must_use]
    pub fn fade_handle(&self, index: usize, clip: &SoundClip, edge: ClipEdge) -> Point {
        let rect = self.clip(index, clip);
        let reach = (clip.fade(edge).length / self.seconds_per_pixel()) as f32;
        let x = match edge {
            ClipEdge::Start => (rect.min_x() + FADE_INSET + reach).min(rect.max_x()),
            ClipEdge::End => (rect.max_x() - FADE_INSET - reach).max(rect.min_x()),
        };
        Point::new(x, rect.min_y() + FADE_INSET)
    }

    #[must_use]
    pub fn content_height(&self, count: usize) -> f32 {
        count as f32 * TRACK_HEIGHT
    }
}

#[must_use]
pub fn level_y(band: Rect, volume: f32) -> f32 {
    let share = (amplitude(volume) / amplitude(LOUDEST))
        .sqrt()
        .clamp(0.0, 1.0);
    band.max_y() - share * band.height()
}

#[must_use]
pub fn volume_at(band: Rect, y: f32) -> f32 {
    let share = ((band.max_y() - y) / band.height().max(1.0)).clamp(0.0, 1.0);
    let gain = share * share * amplitude(LOUDEST);
    let range = SoundSetting::Volume.range();
    decibels(gain).clamp(*range.start(), *range.end())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipPart {
    Body,
    Edge(ClipEdge),
    Fade(ClipEdge),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    Empty,
    Lane {
        track: TrackId,
        time: f64,
    },
    Clip {
        track: TrackId,
        clip: animator_sound::ClipId,
        part: ClipPart,
    },
    VolumeKey {
        track: TrackId,
        frame: u32,
    },
    Volume {
        track: TrackId,
        time: f64,
    },
}

impl Target {
    #[must_use]
    pub fn track(&self) -> Option<TrackId> {
        match *self {
            Self::Empty => None,
            Self::Lane { track, .. }
            | Self::Clip { track, .. }
            | Self::VolumeKey { track, .. }
            | Self::Volume { track, .. } => Some(track),
        }
    }
}

#[must_use]
pub fn hit(frame: &Frame, arrangement: &Arrangement, at: Point) -> Target {
    if !frame.lanes().contains(at) {
        return Target::Empty;
    }
    let tracks = arrangement.tracks();
    let Some(index) = frame.track_at(at.y, tracks.len()) else {
        return Target::Empty;
    };
    let track = &tracks[index];
    let id = track.id();
    let shown: Vec<&SoundClip> = track
        .clips()
        .iter()
        .filter(|clip| {
            let rect = frame.clip(index, clip);
            rect.max_x() + FADE_REACH >= at.x && rect.min_x() - FADE_REACH <= at.x
        })
        .collect();
    for clip in &shown {
        for edge in [ClipEdge::Start, ClipEdge::End] {
            if frame.fade_handle(index, clip, edge).distance(at) <= FADE_REACH {
                return Target::Clip {
                    track: id,
                    clip: clip.id(),
                    part: ClipPart::Fade(edge),
                };
            }
        }
    }
    let band = frame.band(index);
    let automation = track.automation();
    let volume_keys = automation.tracks().keys(&SoundSetting::Volume);
    let key = volume_keys.iter().find(|key| {
        let point = Point::new(frame.axis.x_of(key.frame as f32), level_y(band, key.value));
        point.distance(at) <= KEY_REACH
    });
    if let Some(key) = key {
        return Target::VolumeKey {
            track: id,
            frame: key.frame,
        };
    }
    let time = frame.time_at(at.x);
    let volume = automation.value_at(
        SoundSetting::Volume,
        (time * f64::from(FRAMES_PER_SECOND)) as f32,
    );
    let on_line = band.contains(at) && (level_y(band, volume) - at.y).abs() <= LINE_REACH;
    let edge = shown.iter().find_map(|clip| {
        let rect = frame.clip(index, clip);
        if at.y < rect.min_y() || at.y > rect.max_y() {
            return None;
        }
        let reach = EDGE_REACH.min(rect.width() / 3.0);
        let part = match at.x {
            x if (x - rect.min_x()).abs() <= reach => ClipEdge::Start,
            x if (x - rect.max_x()).abs() <= reach => ClipEdge::End,
            _ => return None,
        };
        Some(Target::Clip {
            track: id,
            clip: clip.id(),
            part: ClipPart::Edge(part),
        })
    });
    if let Some(edge) = edge {
        return edge;
    }
    if on_line {
        return Target::Volume { track: id, time };
    }
    let body = shown
        .iter()
        .find(|clip| frame.clip(index, clip).contains(at));
    match body {
        Some(clip) => Target::Clip {
            track: id,
            clip: clip.id(),
            part: ClipPart::Body,
        },
        None => Target::Lane { track: id, time },
    }
}
