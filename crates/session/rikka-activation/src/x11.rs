use std::ffi::OsStr;
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{self, Write};
use std::ops::RangeInclusive;
use std::os::fd::OwnedFd;
use std::os::linux::net::SocketAddrExt as _;
use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};

use rustix::net::{AddressFamily, SocketAddrUnix, SocketFlags, SocketType};
use rustix::process::{Pid, getpid, getuid, test_kill_process};

use crate::error::{Error, Result};
use crate::stale;

const SOCKET_DIRECTORY: &str = "/tmp/.X11-unix";
const SOCKET_PREFIX: &str = "X";
const SESSION_DISPLAYS: RangeInclusive<u32> = 0..=32;
const LOCK_MODE: u32 = 0o444;
const DIRECTORY_MODE: u32 = 0o755;
const STICKY: u32 = 0o1000;
const BACKLOG: i32 = 128;

#[derive(Debug)]
pub struct XDisplay {
    number: u32,
    sockets: Vec<OwnedFd>,
    claim: Option<Claim>,
}

#[derive(Debug)]
struct Claim {
    socket_file: bool,
}

impl XDisplay {
    pub fn claim() -> Result<XDisplay> {
        XDisplay::claim_in(SESSION_DISPLAYS)
    }

    pub fn claim_in(numbers: RangeInclusive<u32>) -> Result<XDisplay> {
        prepare_directory(Path::new(SOCKET_DIRECTORY))?;
        for number in numbers.clone() {
            match XDisplay::try_claim(number) {
                Ok(Some(display)) => return Ok(display),
                Ok(None) => {}
                Err(error) => tracing::debug!("X display :{number} is unusable: {error}"),
            }
        }
        Err(Error::NoFreeDisplay {
            first: *numbers.start(),
            last: *numbers.end(),
        })
    }

    pub fn adopt(sockets: Vec<OwnedFd>) -> Result<XDisplay> {
        let mut numbers = Vec::with_capacity(sockets.len());
        let sockets = sockets
            .into_iter()
            .map(|socket| {
                let listener = UnixListener::from(socket);
                let address = listener
                    .local_addr()
                    .map_err(Error::io("reading a handed X11 socket's address"))?;
                let named = address
                    .as_pathname()
                    .map(Path::as_os_str)
                    .or_else(|| address.as_abstract_name().map(OsStr::from_bytes));
                numbers.push(named.and_then(display_number));
                Ok(OwnedFd::from(listener))
            })
            .collect::<Result<Vec<OwnedFd>>>()?;
        let number = match numbers.split_first() {
            Some((Some(first), rest)) if rest.iter().all(|number| *number == Some(*first)) => {
                *first
            }
            _ => return Err(Error::UnnamedDisplay),
        };
        Ok(XDisplay {
            number,
            sockets,
            claim: None,
        })
    }

    #[must_use]
    pub fn number(&self) -> u32 {
        self.number
    }

    #[must_use]
    pub fn display(&self) -> String {
        format!(":{}", self.number)
    }

    #[must_use]
    pub fn sockets(&self) -> &[OwnedFd] {
        &self.sockets
    }

    pub fn release_sockets(&mut self) {
        self.sockets.clear();
    }

    fn try_claim(number: u32) -> io::Result<Option<XDisplay>> {
        if !lock(number)? {
            return Ok(None);
        }
        let mut display = XDisplay {
            number,
            sockets: Vec::new(),
            claim: Some(Claim { socket_file: false }),
        };
        let path = socket_path(number);
        display
            .sockets
            .push(listen(&SocketAddrUnix::new_abstract_name(
                path.as_os_str().as_encoded_bytes(),
            )?)?);
        stale::remove(&path)?;
        display.claim = Some(Claim { socket_file: true });
        display.sockets.push(listen(&SocketAddrUnix::new(&path)?)?);
        Ok(Some(display))
    }
}

impl Drop for XDisplay {
    fn drop(&mut self) {
        let Some(claim) = &self.claim else {
            return;
        };
        stale::remove_left(&lock_path(self.number));
        if claim.socket_file {
            stale::remove_left(&socket_path(self.number));
        }
    }
}

fn display_number(named: &OsStr) -> Option<u32> {
    let path = Path::new(named);
    if path.parent() != Some(Path::new(SOCKET_DIRECTORY)) {
        return None;
    }
    path.file_name()?
        .to_str()?
        .strip_prefix(SOCKET_PREFIX)?
        .parse()
        .ok()
}

fn socket_path(number: u32) -> PathBuf {
    Path::new(SOCKET_DIRECTORY).join(format!("{SOCKET_PREFIX}{number}"))
}

fn lock_path(number: u32) -> PathBuf {
    PathBuf::from(format!("/tmp/.X{number}-lock"))
}

fn lock(number: u32) -> io::Result<bool> {
    let path = lock_path(number);
    for _ in 0..2 {
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(LOCK_MODE)
            .open(&path)
        {
            Ok(mut file) => {
                let lock_written = file.write_all(lock_contents(getpid()).as_bytes());
                if let Err(error) = lock_written {
                    fs::remove_file(&path)?;
                    return Err(error);
                }
                return Ok(true);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                if !is_stale(&path)? {
                    return Ok(false);
                }
                fs::remove_file(&path)?;
                stale::remove(&socket_path(number))?;
            }
            Err(error) => return Err(error),
        }
    }
    Ok(false)
}

fn lock_contents(pid: Pid) -> String {
    format!("{:>10}\n", pid.as_raw_nonzero())
}

fn is_stale(path: &Path) -> io::Result<bool> {
    let contents = fs::read_to_string(path)?;
    let Some(pid) = contents.trim().parse::<i32>().ok().and_then(Pid::from_raw) else {
        return Ok(false);
    };
    Ok(test_kill_process(pid) == Err(rustix::io::Errno::SRCH))
}

fn listen(address: &SocketAddrUnix) -> io::Result<OwnedFd> {
    let socket = rustix::net::socket_with(
        AddressFamily::UNIX,
        SocketType::STREAM,
        SocketFlags::CLOEXEC,
        None,
    )?;
    rustix::net::bind(&socket, address)?;
    rustix::net::listen(&socket, BACKLOG)?;
    Ok(socket)
}

fn prepare_directory(path: &Path) -> Result<()> {
    let refuse = |source: io::Error| Error::SocketDirectory {
        path: path.to_owned(),
        source,
    };
    match DirBuilder::new().mode(DIRECTORY_MODE).create(path) {
        Ok(()) => {
            tracing::info!(
                "created {} for this user only; other users cannot start X servers",
                path.display()
            );
            return Ok(());
        }
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(refuse(error)),
    }
    let metadata = fs::symlink_metadata(path).map_err(refuse)?;
    let owner = metadata.uid();
    let trusted_owner = owner == 0 || owner == getuid().as_raw();
    let shared_safely = owner == getuid().as_raw() || metadata.mode() & STICKY != 0;
    if !metadata.is_dir() || !trusted_owner || !shared_safely {
        return Err(refuse(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "it must be a directory owned by root or this user, sticky when shared",
        )));
    }
    Ok(())
}
