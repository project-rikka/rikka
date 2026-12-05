use std::mem::MaybeUninit;
use std::os::fd::{FromRawFd as _, OwnedFd, RawFd};
use std::sync::atomic::{AtomicBool, Ordering};

use rustix::io::{FdFlags, fcntl_setfd};

use crate::protocol::{FIRST_FD, LISTEN_FDNAMES, LISTEN_FDS, LISTEN_PID, NAME_SEPARATOR};
use crate::role::Role;

static TAKEN: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Default)]
pub struct Inherited {
    sockets: Vec<(Role, OwnedFd)>,
}

impl Inherited {
    #[must_use]
    pub fn take() -> Inherited {
        if TAKEN.swap(true, Ordering::AcqRel) {
            return Inherited::default();
        }
        receive()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.sockets.is_empty()
    }

    pub fn take_one(&mut self, role: Role) -> Option<OwnedFd> {
        let index = self.sockets.iter().position(|(held, _)| *held == role)?;
        Some(self.sockets.remove(index).1)
    }

    pub fn take_all(&mut self, role: Role) -> Vec<OwnedFd> {
        let (taken, kept) = std::mem::take(&mut self.sockets)
            .into_iter()
            .partition(|(held, _)| *held == role);
        self.sockets = kept;
        taken.into_iter().map(|(_, socket)| socket).collect()
    }
}

fn receive() -> Inherited {
    let Some(pid) = variable(LISTEN_PID).and_then(|pid| pid.parse::<u32>().ok()) else {
        return Inherited::default();
    };
    if pid != std::process::id() {
        tracing::debug!("sockets were handed to process {pid}, not this one");
        return Inherited::default();
    }
    let Some(count) = variable(LISTEN_FDS).and_then(|count| count.parse::<RawFd>().ok()) else {
        tracing::warn!("{LISTEN_FDS} is not a count; ignoring handed sockets");
        return Inherited::default();
    };
    let names = variable(LISTEN_FDNAMES).unwrap_or_default();
    let mut names = names.split(NAME_SEPARATOR);

    let mut sockets = Vec::new();
    for raw in FIRST_FD..FIRST_FD.saturating_add(count) {
        let name = names.next().unwrap_or_default();
        let Some(kind) = kind_of(raw) else {
            tracing::warn!("handed descriptor {raw} ({name}) is not open");
            continue;
        };
        let socket = unsafe { OwnedFd::from_raw_fd(raw) };
        if kind != libc::S_IFSOCK {
            tracing::warn!("closing handed descriptor {raw} ({name}), which is not a socket");
            continue;
        }
        if let Err(error) = fcntl_setfd(&socket, FdFlags::CLOEXEC) {
            tracing::warn!("failed to keep handed socket {raw} from children: {error}");
        }
        match Role::from_name(name) {
            Some(role) => sockets.push((role, socket)),
            None => tracing::warn!("closing handed socket {raw} with unknown name {name:?}"),
        }
    }
    Inherited { sockets }
}

fn variable(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

fn kind_of(raw: RawFd) -> Option<libc::mode_t> {
    let mut status = MaybeUninit::<libc::stat>::uninit();
    if unsafe { libc::fstat(raw, status.as_mut_ptr()) } != 0 {
        return None;
    }
    let status = unsafe { status.assume_init() };
    Some(status.st_mode & libc::S_IFMT)
}
