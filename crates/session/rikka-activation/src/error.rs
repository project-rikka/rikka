use std::io;
use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("XDG_RUNTIME_DIR is unset or not an absolute path")]
    NoRuntimeDir,
    #[error("socket path {0} exceeds 107 bytes")]
    PathTooLong(PathBuf),
    #[error("{0} is locked by another compositor")]
    Locked(PathBuf),
    #[error("no free socket name between wayland-0 and wayland-32")]
    NoFreeName,
    #[error("no free X display between :{first} and :{last}")]
    NoFreeDisplay { first: u32, last: u32 },
    #[error("cannot use X11 socket directory {}", .path.display())]
    SocketDirectory {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("the inherited Wayland socket is not bound to a path")]
    UnboundWayland,
    #[error("the inherited X11 sockets do not name one display")]
    UnnamedDisplay,
    #[error("{action}: {source}")]
    Io {
        action: String,
        #[source]
        source: io::Error,
    },
}

impl Error {
    pub(crate) fn io(action: impl Into<String>) -> impl FnOnce(io::Error) -> Self {
        let action = action.into();
        move |source| Self::Io { action, source }
    }
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
