use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::fade::Fade;
use crate::gain::{SILENCE_DB, amplitude};
use crate::id::ClipId;

pub(crate) const TIME_EPSILON: f64 = 1e-9;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ClipEdge {
    Start,
    End,
}

impl ClipEdge {
    #[must_use]
    pub fn opposite(self) -> Self {
        match self {
            Self::Start => Self::End,
            Self::End => Self::Start,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SoundClip {
    pub(crate) id: ClipId,
    pub(crate) media: PathBuf,
    pub(crate) media_length: f64,
    pub(crate) start: f64,
    pub(crate) source_in: f64,
    pub(crate) length: f64,
    pub(crate) gain_db: f32,
    pub(crate) fade_in: Fade,
    pub(crate) fade_out: Fade,
}

impl SoundClip {
    pub const SHORTEST: f64 = 0.001;
    pub const LATEST_END: f64 = 1_000_000.0;
    pub const GAIN: RangeInclusive<f32> = SILENCE_DB..=24.0;

    #[must_use]
    pub fn new(media: impl Into<PathBuf>, media_length: f64) -> Self {
        Self {
            id: ClipId(0),
            media: media.into(),
            media_length,
            start: 0.0,
            source_in: 0.0,
            length: media_length,
            gain_db: 0.0,
            fade_in: Fade::NONE,
            fade_out: Fade::NONE,
        }
    }

    #[must_use]
    pub fn with_start(self, start: f64) -> Self {
        Self { start, ..self }
    }

    #[must_use]
    pub fn with_source(self, source_in: f64, length: f64) -> Self {
        Self {
            source_in,
            length,
            ..self
        }
    }

    #[must_use]
    pub fn with_gain(self, gain_db: f32) -> Self {
        Self { gain_db, ..self }
    }

    #[must_use]
    pub fn with_fade(mut self, edge: ClipEdge, fade: Fade) -> Self {
        *self.fade_mut(edge) = fade;
        self
    }

    #[must_use]
    pub fn id(&self) -> ClipId {
        self.id
    }

    #[must_use]
    pub fn media(&self) -> &Path {
        &self.media
    }

    #[must_use]
    pub fn media_length(&self) -> f64 {
        self.media_length
    }

    #[must_use]
    pub fn start(&self) -> f64 {
        self.start
    }

    #[must_use]
    pub fn source_in(&self) -> f64 {
        self.source_in
    }

    #[must_use]
    pub fn length(&self) -> f64 {
        self.length
    }

    #[must_use]
    pub fn end(&self) -> f64 {
        self.start + self.length
    }

    #[must_use]
    pub fn gain_db(&self) -> f32 {
        self.gain_db
    }

    #[must_use]
    pub fn fade(&self, edge: ClipEdge) -> Fade {
        match edge {
            ClipEdge::Start => self.fade_in,
            ClipEdge::End => self.fade_out,
        }
    }

    #[must_use]
    pub fn contains(&self, time: f64) -> bool {
        time >= self.start && time < self.end()
    }

    #[must_use]
    pub fn source_at(&self, time: f64) -> f64 {
        self.source_in + (time - self.start)
    }

    #[must_use]
    pub fn gain_at(&self, time: f64) -> f32 {
        if !self.contains(time) {
            return 0.0;
        }
        let shaped = self.fade_in.gain(time - self.start) * self.fade_out.gain(self.end() - time);
        amplitude(self.gain_db) * shaped as f32
    }

    pub fn fill_gains(&self, start: f64, sample_rate: f64, gains: &mut [f32]) {
        let level = amplitude(self.gain_db);
        let end = self.end();
        for (index, gain) in gains.iter_mut().enumerate() {
            let time = start + index as f64 / sample_rate;
            *gain = match time >= self.start && time < end {
                true => {
                    let shaped =
                        self.fade_in.gain(time - self.start) * self.fade_out.gain(end - time);
                    level * shaped as f32
                }
                false => 0.0,
            };
        }
    }

    pub(crate) fn fade_mut(&mut self, edge: ClipEdge) -> &mut Fade {
        match edge {
            ClipEdge::Start => &mut self.fade_in,
            ClipEdge::End => &mut self.fade_out,
        }
    }

    pub(crate) fn fit_fades(&mut self, yielding: ClipEdge) {
        let kept = yielding.opposite();
        let room = (self.length - self.fade(kept).length.clamp(0.0, self.length)).max(0.0);
        let shrunk = self.fade(yielding).limited(room);
        *self.fade_mut(yielding) = shrunk;
        let rest = (self.length - shrunk.length).max(0.0);
        let held = self.fade(kept).limited(rest);
        *self.fade_mut(kept) = held;
    }

    pub(crate) fn move_start(&mut self, at: f64) {
        let by = at - self.start;
        self.start = at;
        self.source_in = (self.source_in + by).max(0.0);
        self.length -= by;
    }

    pub(crate) fn move_end(&mut self, at: f64) {
        self.length = at - self.start;
    }

    pub(crate) fn checked(mut self) -> Result<Self> {
        let times = [self.media_length, self.start, self.source_in, self.length];
        let fades = [self.fade_in.length, self.fade_out.length];
        if times.iter().chain(&fades).any(|time| !time.is_finite()) || !self.gain_db.is_finite() {
            return Err(Error::NotFinite);
        }
        if fades.iter().any(|length| *length < 0.0) {
            return Err(Error::NegativeFade);
        }
        if self.start < 0.0 {
            return Err(Error::BeforeZero);
        }
        if self.length < Self::SHORTEST - TIME_EPSILON {
            return Err(Error::TooShort);
        }
        if self.end() > Self::LATEST_END {
            return Err(Error::TooLate);
        }
        if self.source_in < -TIME_EPSILON
            || self.source_in + self.length > self.media_length + TIME_EPSILON
        {
            return Err(Error::OutsideMedia);
        }
        self.source_in = self.source_in.max(0.0);
        if !Self::GAIN.contains(&self.gain_db) {
            return Err(Error::GainOutOfRange(self.gain_db));
        }
        self.fit_fades(ClipEdge::End);
        Ok(self)
    }
}
