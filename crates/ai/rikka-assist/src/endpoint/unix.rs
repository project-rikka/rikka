use std::fs::{self, DirBuilder, Permissions};
use std::io;
use std::os::unix::fs::{DirBuilderExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};

use tokio::net::{UnixListener, UnixStream};

use super::{Endpoint, FOLDER, Reader, Writer};

pub(super) const EXTENSION: &str = "sock";

const BINDING: &str = "binding";

const PRIVATE_FOLDER: u32 = 0o700;

const PRIVATE_SOCKET: u32 = 0o600;

pub(crate) struct Listener {
    listener: UnixListener,
    path: PathBuf,
}

pub(super) fn folder() -> Option<PathBuf> {
    Some(rikka_seam::net::socket_path()?.parent()?.join(FOLDER))
}

pub(super) fn prepare(folder: &Path) -> io::Result<()> {
    DirBuilder::new()
        .recursive(true)
        .mode(PRIVATE_FOLDER)
        .create(folder)
}

pub(super) async fn connect(endpoint: &Endpoint) -> io::Result<(Reader, Writer)> {
    let (reader, writer) = UnixStream::connect(endpoint.path()).await?.into_split();
    Ok((Box::new(reader), Box::new(writer)))
}

pub(super) fn forget(endpoint: &Endpoint) {
    if let Err(error) = fs::remove_file(endpoint.path()) {
        tracing::debug!(
            "failed to remove the stale app socket {}: {error}",
            endpoint.path().display()
        );
    }
}

impl Listener {
    pub(crate) fn bind(folder: &Path, kit: &str) -> io::Result<Listener> {
        prepare(folder)?;
        let path = folder.join(Endpoint::file_name(kit, std::process::id()));
        let binding = path.with_extension(BINDING);
        for stale in [&binding, &path] {
            if let Err(error) = fs::remove_file(stale)
                && error.kind() != io::ErrorKind::NotFound
            {
                return Err(error);
            }
        }
        let listener = UnixListener::bind(&binding)?;
        fs::set_permissions(&binding, Permissions::from_mode(PRIVATE_SOCKET))?;
        fs::rename(&binding, &path)?;
        Ok(Listener { listener, path })
    }

    pub(crate) async fn accept(&self) -> io::Result<(Reader, Writer)> {
        let (stream, _) = self.listener.accept().await?;
        let (reader, writer) = stream.into_split();
        Ok((Box::new(reader), Box::new(writer)))
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_file(&self.path) {
            tracing::debug!(
                "failed to remove the app socket {}: {error}",
                self.path.display()
            );
        }
    }
}
