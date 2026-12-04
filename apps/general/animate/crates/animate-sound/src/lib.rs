mod arrangement;
mod automation;
mod clip;
mod clipboard;
mod edit;
mod error;
mod fade;
mod file;
mod gain;
mod id;
mod key;
mod levels;
mod listening;
mod placement;
mod setting;
mod track;

pub use arrangement::Arrangement;
pub use automation::SoundAutomation;
pub use clip::{ClipEdge, SoundClip};
pub use clipboard::ClipBoard;
pub use edit::{Applied, ClipMove, SoundEdit};
pub use error::{Error, Result};
pub use fade::{Fade, FadeShape};
pub use file::{ArrangementFile, TrackFile};
pub use gain::{SILENCE_DB, amplitude, decibels};
pub use id::{ClipId, TrackId};
pub use key::SoundKey;
pub use levels::SoundLevels;
pub use listening::{Listening, PoseTrack, Poses};
pub use placement::{
    AttenuationChange, DISTANCES, Placement, ROLLOFFS, Rendering, Source, Spatial, Stereo,
    fits_scene, scene_attenuation,
};
pub use rikka_spatial_audio::{Attenuation, DistanceModel, Panning};
pub use setting::SoundSetting;
pub use track::{Segment, SoundTrack};
