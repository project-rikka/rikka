use std::os::fd::OwnedFd;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};

use rustix::fs::{FlockOperation, Mode, OFlags};
use rustix::io::Errno;

use crate::error::{Error, Result};
use crate::stale;

const SOCKET_PATH_LIMIT: usize = 107;

const AUTOMATIC_NAMES: u32 = 32;

const LOCK_SUFFIX: &str = ".lock";

#[derive(Debug)]
pub struct WaylandSocket {
    name: String,
    path: PathBuf,
    listener: UnixListener,
    claim: Option<Claim>,
}

#[derive(Debug)]
struct Claim {
    lock_path: PathBuf,
    _lock: OwnedFd,
}

impl WaylandSocket {
    pub fn bind(name: &str) -> Result<WaylandSocket> {
        let path = resolve(name)?;
        if path.as_os_str().len() > SOCKET_PATH_LIMIT {
            return Err(Error::PathTooLong(path));
        }
        let mut lock_path = path.clone().into_os_string();
        lock_path.push(LOCK_SUFFIX);
        let lock_path = PathBuf::from(lock_path);
        let lock = rustix::fs::open(
            &lock_path,
            OFlags::CREATE | OFlags::CLOEXEC | OFlags::RDWR,
            Mode::RUSR | Mode::WUSR | Mode::RGRP | Mode::WGRP,
        )
        .map_err(|error| io_error(format!("opening {}", lock_path.display()), error))?;
        match rustix::fs::flock(&lock, FlockOperation::NonBlockingLockExclusive) {
            Ok(()) => {}
            Err(Errno::WOULDBLOCK) => return Err(Error::Locked(path)),
            Err(error) => return Err(io_error(format!("locking {}", lock_path.display()), error)),
        }
        match rustix::fs::lstat(&path) {
            Ok(stat) if stat.st_mode & (Mode::WUSR.bits() | Mode::WGRP.bits()) != 0 => {
                stale::remove(&path)
                    .map_err(Error::io(format!("removing stale {}", path.display())))?;
            }
            Ok(_) | Err(Errno::NOENT) => {}
            Err(error) => return Err(io_error(format!("inspecting {}", path.display()), error)),
        }
        let listener =
            UnixListener::bind(&path).map_err(Error::io(format!("binding {}", path.display())))?;
        Ok(WaylandSocket {
            name: name.to_owned(),
            path,
            listener,
            claim: Some(Claim {
                lock_path,
                _lock: lock,
            }),
        })
    }

    pub fn bind_free() -> Result<WaylandSocket> {
        for number in 0..=AUTOMATIC_NAMES {
            match WaylandSocket::bind(&format!("wayland-{number}")) {
                Err(Error::Locked(_)) => {}
                bound => return bound,
            }
        }
        Err(Error::NoFreeName)
    }

    pub fn adopt(socket: OwnedFd) -> Result<WaylandSocket> {
        let listener = UnixListener::from(socket);
        let address = listener
            .local_addr()
            .map_err(Error::io("reading the handed Wayland socket's address"))?;
        let path = address
            .as_pathname()
            .ok_or(Error::UnboundWayland)?
            .to_path_buf();
        let runtime = rikka_dirs::runtime_dir();
        let name = match (path.parent(), path.file_name()) {
            (Some(parent), Some(file)) if runtime.as_deref() == Some(parent) => {
                file.to_string_lossy().into_owned()
            }
            _ => path.to_string_lossy().into_owned(),
        };
        Ok(WaylandSocket {
            name,
            path,
            listener,
            claim: None,
        })
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    #[must_use]
    pub fn listener(&self) -> &UnixListener {
        &self.listener
    }
}

impl Drop for WaylandSocket {
    fn drop(&mut self) {
        if let Some(claim) = &self.claim {
            stale::remove_left(&self.path);
            stale::remove_left(&claim.lock_path);
        }
    }
}

fn resolve(name: &str) -> Result<PathBuf> {
    if name.starts_with('/') {
        return Ok(PathBuf::from(name));
    }
    Ok(rikka_dirs::runtime_dir()
        .ok_or(Error::NoRuntimeDir)?
        .join(name))
}

fn io_error(action: String, error: Errno) -> Error {
    Error::Io {
        action,
        source: error.into(),
    }
}
