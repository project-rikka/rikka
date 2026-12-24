use crate::clip::SoundClip;
use crate::id::{ClipId, TrackId};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("there is no {0}")]
    UnknownTrack(TrackId),
    #[error("there is no {0}")]
    UnknownClip(ClipId),
    #[error("time is not a finite number")]
    NotFinite,
    #[error("a clip cannot start before zero")]
    BeforeZero,
    #[error("a clip must end before {} s", SoundClip::LATEST_END)]
    TooLate,
    #[error("a clip must last at least {} s", SoundClip::SHORTEST)]
    TooShort,
    #[error("the clip reaches outside its media")]
    OutsideMedia,
    #[error("a fade cannot be negative")]
    NegativeFade,
    #[error("{0} s is not inside the clip")]
    OutsideClip(f64),
    #[error("clip gain {0} dB is out of range")]
    GainOutOfRange(f32),
    #[error("invalid sound placement")]
    InvalidPlacement,
    #[error("clips overlap on track `{0}`")]
    Overlap(String),
    #[error("unknown sound setting `{0}`")]
    UnknownSetting(String),
    #[error("sound {0} is out of range")]
    OutOfRange(String),
    #[error("invalid {setting} key value at frame {frame}")]
    InvalidKey { setting: String, frame: u32 },
    #[error("duplicate {setting} key at frame {frame}")]
    DuplicateKey { setting: String, frame: u32 },
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
