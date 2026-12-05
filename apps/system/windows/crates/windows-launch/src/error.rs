use std::io;
use std::path::{Path, PathBuf};

use windows_prefix::PrefixId;

use crate::session::Exit;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("failed to locate the session folders: {0}")]
    Dirs(#[from] rikka_dirs::Error),

    #[error("XDG_RUNTIME_DIR is not set")]
    NoRuntimeDir,

    #[error("the Windows host environment is not installed")]
    HostMissing,

    #[error("{runner} does not name a Steam Linux Runtime")]
    NoRuntime { runner: String },

    #[error("{runner} needs {wanted}, but {given} was given")]
    RuntimeMismatch {
        runner: String,
        wanted: &'static str,
        given: &'static str,
    },

    #[error(transparent)]
    Runtime(#[from] windows_runtime::Error),

    #[error("invalid label \"{0}\"")]
    InvalidLabel(String),

    #[error("{} is not an absolute file path", .0.display())]
    InvalidHostTarget(PathBuf),

    #[error("working directory {0} does not exist in the prefix")]
    MissingWorkingDirectory(String),

    #[error("working directory {0} is not shared with the container")]
    UnreachableWorkingDirectory(String),

    #[error("{} is not reachable through a drive grant", .0.display())]
    NotGranted(PathBuf),

    #[error("{} contains a colon and cannot be shared with the container", .0.display())]
    Unshareable(PathBuf),

    #[error("every drive letter is taken")]
    NoFreeDrive,

    #[error(transparent)]
    Settings(#[from] windows_settings::Error),

    #[error(transparent)]
    ProtonfixesId(#[from] windows_umu_database::Error),

    #[error(transparent)]
    Prefix(#[from] windows_prefix::Error),

    #[error("{} is missing from the runner", .0.display())]
    NoWineserver(PathBuf),

    #[error("prefix `{prefix}` is in use")]
    PrefixBusy { prefix: PrefixId },

    #[error("stopping prefix `{prefix}` failed with {exit:?}")]
    StopFailed { prefix: PrefixId, exit: Exit },

    #[error("setting up prefix `{prefix}` failed with {exit:?}")]
    SetupFailed { prefix: PrefixId, exit: Exit },

    #[error("failed to start {}: {source}", program.display())]
    Spawn {
        program: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error("failed to {action} {}: {source}", path.display())]
    Io {
        action: &'static str,
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error("failed to {action} process {pid}: {source}")]
    Process {
        action: &'static str,
        pid: i32,
        #[source]
        source: io::Error,
    },

    #[error(transparent)]
    Watch(#[from] rikka_watch::Error),

    #[error(transparent)]
    File(#[from] rikka_file_format::Error),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

pub(crate) fn io<'a>(action: &'static str, path: &'a Path) -> impl FnOnce(io::Error) -> Error + 'a {
    move |source| Error::Io {
        action,
        path: path.to_owned(),
        source,
    }
}

pub(crate) fn process(action: &'static str, pid: i32) -> impl FnOnce(rustix::io::Errno) -> Error {
    move |errno| Error::Process {
        action,
        pid,
        source: errno.into(),
    }
}
