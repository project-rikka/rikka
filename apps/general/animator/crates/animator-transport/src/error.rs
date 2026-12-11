use std::convert::Infallible;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("cannot read the sound: {0}")]
    Decode(rikka_audio_decode::Error),
    #[error("the file holds no sound track")]
    NoSound,
    #[error("the sound holds no samples")]
    Empty,
    #[error("cannot open the sound output: {0}")]
    Output(#[from] rikka_audio::Error),
    #[error("cannot start the sound thread: {0}")]
    Thread(#[from] std::io::Error),
    #[error("cannot start the sound thread: {0}")]
    Spawn(#[from] rikka_worker::Error<Infallible>),
    #[error("the sound decoder stopped")]
    Stopped,
}

impl From<rikka_audio_decode::Error> for Error {
    fn from(error: rikka_audio_decode::Error) -> Self {
        match error {
            rikka_audio_decode::Error::NoAudioTrack => Self::NoSound,
            error => Self::Decode(error),
        }
    }
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
