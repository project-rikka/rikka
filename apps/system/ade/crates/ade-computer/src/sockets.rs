use std::ffi::OsString;
use std::io;
use std::ops::RangeInclusive;
use std::os::fd::{AsFd, BorrowedFd};
use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::fs::DirBuilderExt as _;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use rikka_activation::{Handover, Role, WaylandSocket, XDisplay};
use rikka_seam::net::SOCKET_ENV;
use rikka_session::environment::BUS_ADDRESS_ENV;
use rikka_session::profile::{PROFILE_ENV, Profile};
use rustix::fs::{OFlags, fcntl_getfl, fcntl_setfl};
use rustix::io::Errno;
use rustix::net::SocketFlags;

use crate::environment::Environment;
use crate::error::{Error, Result};

const DISPLAY_PREFIX: &str = "rikka-computer";

const BUS_SOCKET: &str = "bus";

const ENVIRONMENT_FILE: &str = "session.env";

const FOLDER_MODE: u32 = 0o700;

const MACHINE_DISPLAYS: RangeInclusive<u32> = 100..=199;

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

#[derive(Debug)]
pub(crate) struct Sockets {
    wayland: WaylandSocket,
    x11: Option<XDisplay>,
    seam: Bound,
    bus: Bound,
    folder: Folder,
}

impl Sockets {
    pub(crate) fn claim() -> Result<Sockets> {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let name = format!("{DISPLAY_PREFIX}-{}-{id}", std::process::id());
        let seam = rikka_seam::net::socket_path_for(&name).ok_or(Error::NoRuntimeDir)?;
        let folder = Folder::create(seam.parent().ok_or(Error::NoRuntimeDir)?)?;
        let wayland = WaylandSocket::bind(&name)?;
        nonblocking(wayland.listener().as_fd())?;
        let seam = Bound::bind(seam)?;
        let bus = Bound::bind(folder.path.join(BUS_SOCKET))?;
        let x11 = match XDisplay::claim_in(MACHINE_DISPLAYS) {
            Ok(display) => {
                for socket in display.sockets() {
                    nonblocking(socket.as_fd())?;
                }
                Some(display)
            }
            Err(error) => {
                tracing::warn!(%error, "the machine gets no X11 display");
                None
            }
        };
        Ok(Sockets {
            wayland,
            x11,
            seam,
            bus,
            folder,
        })
    }

    pub(crate) fn socket(&self) -> PathBuf {
        self.wayland.path().to_path_buf()
    }

    pub(crate) fn folder(&self) -> &Path {
        &self.folder.path
    }

    pub(crate) fn environment_file(&self) -> PathBuf {
        self.folder.path.join(ENVIRONMENT_FILE)
    }

    pub(crate) fn environment(&self) -> Environment {
        let mut variables: Vec<(OsString, OsString)> = vec![
            ("WAYLAND_DISPLAY".into(), self.wayland.name().into()),
            (SOCKET_ENV.into(), self.seam.path.clone().into()),
            (BUS_ADDRESS_ENV.into(), bus_address(&self.bus.path).into()),
            (PROFILE_ENV.into(), Profile::Simple.name().into()),
        ];
        if let Some(x11) = &self.x11 {
            variables.push(("DISPLAY".into(), x11.display().into()));
            variables.push((
                "XMODIFIERS".into(),
                format!("@im={}", rikka_ime::IM_NAME).into(),
            ));
        }
        Environment::new(variables)
    }

    pub(crate) fn handover(&self) -> io::Result<Handover> {
        let mut handover = Handover::new()
            .socket(Role::Wayland, self.wayland.listener().as_fd())?
            .socket(Role::Seam, self.seam.listener.as_fd())?
            .socket(Role::Bus, self.bus.listener.as_fd())?;
        for socket in self.x11.iter().flat_map(XDisplay::sockets) {
            handover = handover.socket(Role::X11, socket.as_fd())?;
        }
        Ok(handover)
    }

    pub(crate) fn listening(&self) -> Vec<BorrowedFd<'_>> {
        let mut listening = vec![
            self.wayland.listener().as_fd(),
            self.seam.listener.as_fd(),
            self.bus.listener.as_fd(),
        ];
        listening.extend(self.x11.iter().flat_map(XDisplay::sockets).map(AsFd::as_fd));
        listening
    }

    pub(crate) fn refuse_waiting(&self) {
        for socket in self.listening() {
            loop {
                match rustix::net::accept_with(socket, SocketFlags::CLOEXEC) {
                    Ok(refused) => drop(refused),
                    Err(Errno::INTR) => {}
                    Err(Errno::AGAIN) => break,
                    Err(error) => {
                        tracing::warn!(%error, "failed to refuse a waiting connection");
                        break;
                    }
                }
            }
        }
    }
}

#[derive(Debug)]
struct Bound {
    path: PathBuf,
    listener: UnixListener,
}

impl Bound {
    fn bind(path: PathBuf) -> Result<Bound> {
        Ok(Bound {
            listener: rikka_seam::net::bind(&path)?,
            path,
        })
    }
}

impl Drop for Bound {
    fn drop(&mut self) {
        if let Err(error) = std::fs::remove_file(&self.path)
            && error.kind() != io::ErrorKind::NotFound
        {
            tracing::warn!(%error, path = %self.path.display(), "failed to remove a machine socket");
        }
    }
}

#[derive(Debug)]
struct Folder {
    path: PathBuf,
}

impl Folder {
    fn create(path: &Path) -> Result<Folder> {
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(FOLDER_MODE)
            .create(path)?;
        Ok(Folder {
            path: path.to_path_buf(),
        })
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        if let Err(error) = std::fs::remove_dir(&self.path)
            && error.kind() != io::ErrorKind::NotFound
        {
            tracing::debug!(%error, path = %self.path.display(), "left the machine's folder");
        }
    }
}

fn nonblocking(socket: BorrowedFd<'_>) -> io::Result<()> {
    let flags = fcntl_getfl(socket)?;
    fcntl_setfl(socket, flags | OFlags::NONBLOCK)?;
    Ok(())
}

fn bus_address(path: &Path) -> String {
    let mut address = String::from("unix:path=");
    for byte in path.as_os_str().as_bytes() {
        match byte {
            b'-' | b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'_' | b'/' | b'.' | b'\\' | b'*' => {
                address.push(char::from(*byte));
            }
            other => address.push_str(&format!("%{other:02x}")),
        }
    }
    address
}
