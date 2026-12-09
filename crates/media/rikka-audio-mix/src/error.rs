use std::convert::Infallible;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Decode(#[from] rikka_audio_decode::Error),

    #[error(transparent)]
    Io(#[from] std::io::Error),

    #[error("failed to start thread `{name}`")]
    Thread {
        name: &'static str,
        #[source]
        source: rikka_worker::Error<Infallible>,
    },
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
