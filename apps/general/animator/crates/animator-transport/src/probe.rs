use std::path::Path;

use crate::error::{Error, Result};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Probe {
    pub length: f64,
    pub channels: u16,
    pub sample_rate: u32,
}

pub fn probe(path: &Path) -> Result<Probe> {
    let info = rikka_audio_decode::read(path).probe()?;
    let rate = f64::from(info.sample_rate.max(1));
    let length = match (info.frames, info.duration) {
        (Some(frames), _) => frames as f64 / rate,
        (None, Some(duration)) => duration.as_secs_f64(),
        (None, None) => {
            let sound = rikka_audio_decode::read(path).decode()?;
            sound.frames() as f64 / f64::from(sound.sample_rate().max(1))
        }
    };
    match length > 0.0 {
        true => Ok(Probe {
            length,
            channels: info.channels,
            sample_rate: info.sample_rate,
        }),
        false => Err(Error::Empty),
    }
}
