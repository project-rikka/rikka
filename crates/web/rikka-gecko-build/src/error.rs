use std::io;
use std::path::PathBuf;
use std::process::ExitStatus;

#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
    #[error(
        "usage: rikka-gecko-build --source <tarball> --engine <dir> --toolchain <json> --out <dir> --linkage <session|portable>"
    )]
    Usage,
    #[error("failed to {action} {}: {source}", path.display())]
    Io {
        action: &'static str,
        path: PathBuf,
        source: io::Error,
    },
    #[error("failed to parse the Gecko toolchain {}: {source}", path.display())]
    Toolchain {
        path: PathBuf,
        source: serde_json::Error,
    },
    #[error("{} has no first line naming the Firefox build", path.display())]
    SourceStamp { path: PathBuf },
    #[error("{} is not a UTF-8 path", path.display())]
    Path { path: PathBuf },
    #[error("{program} failed with {status}")]
    Failed { program: String, status: ExitStatus },
}

pub(crate) type Result<T, E = Error> = std::result::Result<T, E>;

pub(crate) fn io(
    action: &'static str,
    path: impl Into<PathBuf>,
) -> impl FnOnce(io::Error) -> Error {
    let path = path.into();
    move |source| Error::Io {
        action,
        path,
        source,
    }
}
