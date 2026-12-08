use std::time::Duration;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("XDG_RUNTIME_DIR is not set")]
    NoRuntimeDir,

    #[error("failed to spawn process: {0}")]
    Spawn(#[source] std::io::Error),

    #[error("compositor did not become ready within {} s", .0.as_secs())]
    StartupTimeout(Duration),

    #[error("session has stopped")]
    Stopped,

    #[error("the machine failed to start: {0}")]
    Unavailable(String),

    #[error("the machine already runs with a {0} screen; close it first to change the size")]
    Running(crate::display::Display),

    #[error("failed to reserve the machine's sockets: {0}")]
    Sockets(#[from] rikka_activation::Error),

    #[error("failed to reserve the machine's bus: {0}")]
    BusSocket(#[from] rikka_private_bus::Error),

    #[error("the machine's bus failed to start: {0}")]
    Bus(String),

    #[error("screen capture failed: {0}")]
    Capture(String),

    #[error("input injection failed: {0}")]
    Input(String),

    #[error("({x}, {y}) is outside the {width}x{height} screen")]
    OutOfBounds {
        x: u32,
        y: u32,
        width: u32,
        height: u32,
    },

    #[error("region {region} is outside the {width}x{height} screen")]
    RegionOutside {
        region: crate::region::Region,
        width: u32,
        height: u32,
    },

    #[error("unknown scroll direction {0:?}")]
    UnknownScrollDirection(String),

    #[error("no command given")]
    EmptyCommand,

    #[error("no matching window appeared within {} ms", .0.as_millis())]
    WindowTimeout(Duration),

    #[error("screen kept changing for {} ms", .0.as_millis())]
    IdleTimeout(Duration),

    #[error(transparent)]
    Io(#[from] std::io::Error),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

pub(crate) fn capture(error: impl std::fmt::Display) -> Error {
    Error::Capture(error.to_string())
}

pub(crate) fn input(error: impl std::fmt::Display) -> Error {
    Error::Input(error.to_string())
}
