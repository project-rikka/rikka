use rikka_audio_mix::MAX_CHANNELS;

use crate::error::{Error, Result, Role};

pub(crate) fn check_channels(channels: u16, role: Role) -> Result<()> {
    match channels {
        0 => Err(Error::NoChannels(role)),
        _ if usize::from(channels) > MAX_CHANNELS => Err(Error::TooManyChannels {
            role,
            channels,
            most: MAX_CHANNELS,
        }),
        _ => Ok(()),
    }
}
