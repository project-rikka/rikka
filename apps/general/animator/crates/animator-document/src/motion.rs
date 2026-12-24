use std::path::Path;

use animator_fluid::{Emitter, EmitterFile, EmitterId};
use animator_look::{Look, LookFile, shared_library};
use animator_motion::{CameraFile, CameraMotion, Take, TakeFile};
use animator_sound::{SoundTrack, TrackFile};
use animator_wind::{WindFile, WindMotion};
use rikka_file_format::JsonFormat;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use rikka_fs::relative_path;

use crate::paths::folder_of;
use crate::prop::{PropBody, PropRecord};

const FORMAT: JsonFormat = JsonFormat::new("rikka-motion");

#[derive(Clone, Debug, PartialEq)]
pub enum Motion {
    Figure(Box<Take>),
    Camera(Box<CameraMotion>),
    Look(Box<Look>),
    Fluid(Box<Emitter>),
    Wind(Box<WindMotion>),
    Stage(Box<PropRecord>),
    Item(Box<PropRecord>),
    Sound(Box<SoundTrack>),
}

impl Motion {
    pub const EXTENSION: &'static str = "rmotion";
    pub const MIME: &'static str = "model/x.rikka-motion";

    pub fn save(&self, path: impl AsRef<Path>) -> Result<()> {
        let path = path.as_ref();
        let body = match self {
            Self::Sound(track) => {
                let folder = folder_of(path).map_err(Error::Folder)?;
                let mut portable = (**track).clone();
                portable.map_media(|media| {
                    relative_path(media, &folder).unwrap_or_else(|| media.to_path_buf())
                });
                Body::Sound(TrackFile::from_track(&portable))
            }
            _ => Body::from_motion(self),
        };
        Ok(FORMAT.save_document(path, &body, |body| body.motion().map(drop))?)
    }

    pub fn load(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let mut motion = FORMAT.load::<Body>(path)?.motion()?;
        if let Self::Sound(track) = &mut motion {
            let folder = folder_of(path).map_err(Error::Folder)?;
            track.map_media(|media| folder.join(media));
        }
        Ok(motion)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Body {
    Figure(TakeFile),
    Camera(CameraFile),
    Look(LookFile),
    Fluid(EmitterFile),
    Wind(WindFile),
    Stage(PropBody),
    Item(PropBody),
    Sound(TrackFile),
}

impl Body {
    fn from_motion(motion: &Motion) -> Self {
        match motion {
            Motion::Figure(take) => Self::Figure(TakeFile::from_take(take)),
            Motion::Camera(camera) => Self::Camera(CameraFile::from_motion(camera)),
            Motion::Look(look) => Self::Look(LookFile::from_look(look)),
            Motion::Fluid(emitter) => Self::Fluid(EmitterFile::from_emitter(emitter)),
            Motion::Wind(wind) => Self::Wind(WindFile::from_motion(wind)),
            Motion::Stage(record) => Self::Stage(PropBody::from_record(record)),
            Motion::Item(record) => Self::Item(PropBody::from_record(record)),
            Motion::Sound(track) => Self::Sound(TrackFile::from_track(track)),
        }
    }

    fn motion(self) -> Result<Motion> {
        Ok(match self {
            Self::Figure(file) => Motion::Figure(Box::new(file.take()?)),
            Self::Camera(file) => Motion::Camera(Box::new(file.motion()?)),
            Self::Look(file) => Motion::Look(Box::new(file.look(shared_library())?)),
            Self::Fluid(file) => Motion::Fluid(Box::new(file.emitter(EmitterId(0))?)),
            Self::Wind(file) => Motion::Wind(Box::new(file.motion()?)),
            Self::Stage(body) => Motion::Stage(Box::new(body.record()?)),
            Self::Item(body) => Motion::Item(Box::new(body.record()?)),
            Self::Sound(file) => Motion::Sound(Box::new(file.track()?)),
        })
    }
}
