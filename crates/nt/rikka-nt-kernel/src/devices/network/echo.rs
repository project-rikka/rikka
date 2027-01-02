use crate::bytes::{half, word};
use std::io;
use std::mem::{MaybeUninit, offset_of, zeroed};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use rikka_nt_abi::NtStatus;

use super::Call;
use crate::cpu::{Answer, DriverFunction, User, call_function, driver_functions};
use crate::memory::{Placement, Protect};
use crate::narrow::Width;
use crate::process::Process;
use crate::services::arguments::Service;
use crate::services::start_thread;

const KEY_LEN: usize = 0x20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Version {
    Four,
    Six,
}

pub(super) fn version_of(call: &Call) -> Option<Version> {
    const ECHO_TABLE: u64 = 4;
    if call.word(3) as u32 as u64 != ECHO_TABLE {
        return None;
    }
    match call.module(2).ok()? {
        super::Module::Internet4 => Some(Version::Four),
        super::Module::Internet6 => Some(Version::Six),
        _ => None,
    }
}

#[derive(Clone, Debug)]
struct Echo {
    version: Version,
    key: Vec<u8>,
    callback: u64,
    data: Vec<u8>,
    reply: u64,
    reply_room: usize,
    patience: Duration,
    hops: Option<u8>,
    is_whole: bool,
    source: Vec<u8>,
    target: Vec<u8>,
    scope: u32,
}

#[derive(Clone, Debug, Default)]
struct Outcome {
    status: NtStatus,
    error: Option<(u8, u8)>,
    from: Vec<u8>,
    scope: u32,
    data: Vec<u8>,
    hops: u8,
    took: Duration,
}

fn callback_near(address: u64, version: Version) -> Option<u64> {
    const PROLOGUE: [u8; 31] = [
        0x48, 0x8b, 0xc4, 0x48, 0x89, 0x58, 0x08, 0x48, 0x89, 0x68, 0x10, 0x48, 0x89, 0x70, 0x18,
        0x48, 0x89, 0x78, 0x20, 0x41, 0x56, 0x48, 0x83, 0xec, 0x40, 0x4c, 0x8b, 0x32, 0x49, 0x8b,
        0xf8,
    ];
    const LEN_OF_REPLY_6: [u8; 5] = [0xbd, 0x24, 0, 0, 0];
    let images = Process::current().memory.images();
    let image = images
        .into_iter()
        .rev()
        .find(|image| image.base as u64 <= address)?;
    let len = (address - image.base as u64) as usize;
    let code = User::<u8>::new(image.base as u64).read_all(len).ok()?;
    let is_it = |at: &usize| {
        let after = &code[at + PROLOGUE.len()..];
        after.starts_with(&LEN_OF_REPLY_6) == (version == Version::Six)
    };
    let mut starts = (0..code
        .len()
        .saturating_sub(PROLOGUE.len() + LEN_OF_REPLY_6.len()))
        .filter(|at| code[*at..].starts_with(&PROLOGUE));
    starts.find(is_it).map(|at| image.base as u64 + at as u64)
}

impl Echo {
    fn read(call: &Call, version: Version) -> Result<Self, NtStatus> {
        const KEY: usize = 5;
        const WANTED: usize = 7;
        const NO_CHOICE: u8 = 0xff;
        if Width::of_process() == Width::Narrow {
            return Err(NtStatus::NOT_SUPPORTED);
        }
        static CALLBACKS: [OnceLock<Option<u64>>; 2] = [OnceLock::new(), OnceLock::new()];
        let callback = CALLBACKS[usize::from(version == Version::Six)]
            .get_or_init(|| callback_near(call.word(2), version))
            .ok_or(NtStatus::NOT_SUPPORTED)?;
        let read = |index: usize| {
            let column = call.column(index);
            column.to.read_all(column.len)
        };
        let (key, wanted) = (read(KEY)?, read(WANTED)?);
        if key.len() < KEY_LEN {
            return Err(NtStatus::INVALID_PARAMETER);
        }
        let len = half(&wanted, 0) as usize;
        let head = half(&wanted, 0x18);
        let (hops_at, whole_at) = match version {
            Version::Four => (0x34, 0x38),
            Version::Six => (0x34, 0x35),
        };
        let bytes = |range: std::ops::Range<usize>| wanted.get(range).unwrap_or_default().to_vec();
        let (source, target) = match version {
            Version::Four => (bytes(0x3c..0x40), bytes(0x40..0x44)),
            Version::Six => (bytes(0x38..0x48), bytes(0x48..0x58)),
        };
        let hops = wanted.get(hops_at).copied();
        Ok(Self {
            version,
            key,
            callback,
            data: User::new(word(&wanted, 8)).read_all(len)?,
            reply: word(&wanted, 0x10) + u64::from(head),
            reply_room: half(&wanted, 4).saturating_sub(head) as usize,
            patience: Duration::from_millis(half(&wanted, 0x1c).into()),
            hops: hops.filter(|hops| *hops != NO_CHOICE),
            is_whole: version == Version::Four && wanted.get(whole_at).is_some_and(|is| *is != 0),
            source,
            target,
            scope: half(&wanted, 0x30),
        })
    }

    fn address(&self, address: &[u8]) -> Vec<u8> {
        match self.version {
            Version::Four => {
                let family = (libc::AF_INET as u16).to_ne_bytes();
                [&family[..], &[0; 2], address, &[0; 8]].concat()
            }
            Version::Six => {
                let family = (libc::AF_INET6 as u16).to_ne_bytes();
                let scope = self.scope.to_ne_bytes();
                [&family[..], &[0; 6], address, &scope].concat()
            }
        }
    }

    fn open(&self) -> io::Result<OwnedFd> {
        let (family, protocol) = match self.version {
            Version::Four => (libc::AF_INET, libc::IPPROTO_ICMP),
            Version::Six => (libc::AF_INET6, libc::IPPROTO_ICMPV6),
        };
        let kind = libc::SOCK_DGRAM | libc::SOCK_CLOEXEC;
        let socket = checked(unsafe { libc::socket(family, kind, protocol) } as isize)?;
        let socket = unsafe { OwnedFd::from_raw_fd(socket as i32) };
        let set = |level: i32, name: i32, value: i32| {
            let len = size_of::<i32>() as u32;
            let value = (&raw const value).cast();
            checked(
                unsafe { libc::setsockopt(socket.as_raw_fd(), level, name, value, len) } as isize,
            )
        };
        match self.version {
            Version::Four => {
                set(libc::IPPROTO_IP, libc::IP_RECVERR, 1)?;
                set(libc::IPPROTO_IP, libc::IP_RECVTTL, 1)?;
                if let Some(hops) = self.hops {
                    set(libc::IPPROTO_IP, libc::IP_TTL, hops.max(1).into())?;
                }
                let discovery = if self.is_whole {
                    libc::IP_PMTUDISC_DO
                } else {
                    libc::IP_PMTUDISC_DONT
                };
                set(libc::IPPROTO_IP, libc::IP_MTU_DISCOVER, discovery)?;
            }
            Version::Six => {
                set(libc::IPPROTO_IPV6, libc::IPV6_RECVERR, 1)?;
                set(libc::IPPROTO_IPV6, libc::IPV6_RECVHOPLIMIT, 1)?;
                if let Some(hops) = self.hops {
                    set(
                        libc::IPPROTO_IPV6,
                        libc::IPV6_UNICAST_HOPS,
                        hops.max(1).into(),
                    )?;
                }
            }
        }
        if self.source.iter().any(|byte| *byte != 0) {
            let source = self.address(&self.source);
            checked(unsafe {
                libc::bind(
                    socket.as_raw_fd(),
                    source.as_ptr().cast(),
                    source.len() as u32,
                )
            } as isize)?;
        }
        Ok(socket)
    }

    fn send(&self) -> io::Result<Outcome> {
        const REQUEST_4: u8 = 8;
        const REQUEST_6: u8 = 128;
        const HEAD_LEN: usize = 8;
        let socket = self.open()?;
        let kind = match self.version {
            Version::Four => REQUEST_4,
            Version::Six => REQUEST_6,
        };
        let packet = [&[kind, 0, 0, 0, 0, 0, 0, 1], self.data.as_slice()].concat();
        let target = self.address(&self.target);
        let start = Instant::now();
        checked(unsafe {
            libc::sendto(
                socket.as_raw_fd(),
                packet.as_ptr().cast(),
                packet.len(),
                0,
                target.as_ptr().cast(),
                target.len() as u32,
            )
        })?;
        let left = self.patience.saturating_sub(start.elapsed());
        let mut waiting = libc::pollfd {
            fd: socket.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        let milliseconds = left.as_micros().div_ceil(1000) as i32;
        let ready = checked(unsafe { libc::poll(&raw mut waiting, 1, milliseconds) } as isize)?;
        let took = start.elapsed();
        if ready == 0 {
            return Ok(Outcome {
                status: NtStatus::TIMEOUT,
                ..Outcome::default()
            });
        }
        let has_error = waiting.revents & libc::POLLERR != 0;
        let received = receive(&socket, packet.len(), has_error)?;
        Ok(match received.error {
            Some((kind, code)) => Outcome {
                status: NtStatus::UNSUCCESSFUL,
                error: Some((kind, code)),
                from: received.from,
                scope: received.scope,
                took,
                ..Outcome::default()
            },
            None => Outcome {
                data: received.data.get(HEAD_LEN..).unwrap_or_default().to_vec(),
                took,
                ..received
            },
        })
    }

    fn describe(&self, outcome: &Outcome, len: usize) -> Vec<u8> {
        let mut told = vec![0; 0x40];
        let mut put = |at: usize, bytes: &[u8]| told[at..at + bytes.len()].copy_from_slice(bytes);
        put(0, &outcome.status.0.to_le_bytes());
        if let Some((kind, code)) = outcome.error {
            put(4, &1u32.to_le_bytes());
            put(8, &u32::from(kind).to_le_bytes());
            put(12, &u32::from(code).to_le_bytes());
        }
        put(0x10, &(len as u32).to_le_bytes());
        put(0x14, &[outcome.hops]);
        let milliseconds = outcome.took.as_millis() as u32;
        put(0x18, &milliseconds.to_le_bytes());
        put(0x1c, &outcome.from);
        if self.version == Version::Six {
            put(0x2c, &outcome.scope.to_le_bytes());
        }
        told
    }

    fn finish(self) -> Result<(), NtStatus> {
        let mut outcome = self.send().unwrap_or_else(|error| Outcome {
            status: refusal(&error),
            ..Outcome::default()
        });
        let len = outcome.data.len().min(self.reply_room);
        if len < outcome.data.len() {
            outcome.status = NtStatus::BUFFER_OVERFLOW;
        }
        User::new(self.reply).write_all(&outcome.data[..len])?;
        let told = self.describe(&outcome, len);
        let memory = &Process::current().memory;
        let room = memory.allocate(
            4 * KEY_LEN + told.len(),
            Placement::ANYWHERE,
            Protect::READ_WRITE,
        )?;
        let base = room.start as u64;
        let (key_at, told_at) = (base + 0x20, base + 0x60);
        User::new(base).write_all(&[key_at, 0, 0, told_at])?;
        User::new(key_at).write_all(&self.key)?;
        User::new(told_at).write_all(&told)?;
        call_function(self.callback, &[0, base, base + 0x10])?;
        memory.release(room.start, 0).map(drop)
    }
}

fn checked(result: isize) -> io::Result<isize> {
    if result < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(result)
    }
}

fn refusal(error: &io::Error) -> NtStatus {
    const TOO_LONG: NtStatus = NtStatus(0xc000_0206);
    match error.raw_os_error() {
        Some(libc::EMSGSIZE) => TOO_LONG,
        Some(libc::ENETUNREACH | libc::EHOSTUNREACH) => NtStatus::HOST_UNREACHABLE,
        _ => {
            tracing::debug!("failed to send echo request: {error}");
            NtStatus::INSUFFICIENT_RESOURCES
        }
    }
}

fn receive(socket: &OwnedFd, len: usize, has_error: bool) -> io::Result<Outcome> {
    const CONTROL_LEN: usize = 256;
    let mut data = vec![0; len];
    let mut control = [0u64; CONTROL_LEN / 8];
    let mut from: libc::sockaddr_storage = unsafe { zeroed() };
    let mut part = libc::iovec {
        iov_base: data.as_mut_ptr().cast(),
        iov_len: data.len(),
    };
    let mut message: libc::msghdr = unsafe { zeroed() };
    message.msg_name = (&raw mut from).cast();
    message.msg_namelen = size_of_val(&from) as u32;
    message.msg_iov = &raw mut part;
    message.msg_iovlen = 1;
    message.msg_control = control.as_mut_ptr().cast();
    message.msg_controllen = CONTROL_LEN;
    let flags = if has_error { libc::MSG_ERRQUEUE } else { 0 };
    let received =
        checked(unsafe { libc::recvmsg(socket.as_raw_fd(), &raw mut message, flags) })? as usize;
    data.truncate(received);
    let mut outcome = Outcome {
        data,
        ..Outcome::default()
    };
    (outcome.from, outcome.scope) = address_of((&raw const from).cast());
    let mut next = unsafe { libc::CMSG_FIRSTHDR(&raw const message) };
    while let Some(head) = unsafe { next.as_ref() } {
        let contents = unsafe { libc::CMSG_DATA(next) };
        match (head.cmsg_level, head.cmsg_type) {
            (libc::IPPROTO_IP, libc::IP_TTL) | (libc::IPPROTO_IPV6, libc::IPV6_HOPLIMIT) => {
                outcome.hops = unsafe { contents.cast::<i32>().read_unaligned() } as u8;
            }
            (libc::IPPROTO_IP, libc::IP_RECVERR) | (libc::IPPROTO_IPV6, libc::IPV6_RECVERR) => {
                let mut error = MaybeUninit::<libc::sock_extended_err>::uninit();
                unsafe {
                    error
                        .as_mut_ptr()
                        .write(contents.cast::<libc::sock_extended_err>().read_unaligned());
                    let error = error.assume_init();
                    outcome.error = Some((error.ee_type, error.ee_code));
                    let offender = contents.add(size_of::<libc::sock_extended_err>());
                    (outcome.from, outcome.scope) = address_of(offender.cast());
                }
            }
            _ => {}
        }
        next = unsafe { libc::CMSG_NXTHDR(&raw const message, next) };
    }
    Ok(outcome)
}

fn address_of(address: *const libc::sockaddr) -> (Vec<u8>, u32) {
    unsafe {
        let family = (&raw const (*address).sa_family).read_unaligned();
        let bytes = address.cast::<u8>();
        match i32::from(family) {
            libc::AF_INET => {
                let at = offset_of!(libc::sockaddr_in, sin_addr);
                (std::slice::from_raw_parts(bytes.add(at), 4).to_vec(), 0)
            }
            libc::AF_INET6 => {
                let at = offset_of!(libc::sockaddr_in6, sin6_addr);
                let scope = offset_of!(libc::sockaddr_in6, sin6_scope_id);
                (
                    std::slice::from_raw_parts(bytes.add(at), 16).to_vec(),
                    bytes.add(scope).cast::<u32>().read_unaligned(),
                )
            }
            _ => (Vec::new(), 0),
        }
    }
}

fn waiter() -> Result<u64, NtStatus> {
    static WAITER: OnceLock<Result<u64, NtStatus>> = OnceLock::new();
    let run = |echo: u64| -> u64 {
        let echo = unsafe { Box::from_raw(echo as *mut Echo) };
        if let Err(status) = echo.finish() {
            tracing::warn!(%status, "failed to tell of echo");
        }
        0
    };
    *WAITER.get_or_init(|| {
        let functions = [DriverFunction {
            name: "echo waiter",
            answer: Answer::Kernel(run.entry()),
            floats: &[],
        }];
        driver_functions(&functions).map(|addresses| addresses[0])
    })
}

pub(super) fn send(call: &Call, version: Version) -> Result<(), NtStatus> {
    const FORGETS: u64 = 7;
    if call.word(4) >> 32 == FORGETS {
        return Ok(());
    }
    let echo = Box::new(Echo::read(call, version)?);
    let waiter = waiter()?;
    let echo = Box::into_raw(echo);
    let started = start_thread(&Process::current_shared(), waiter, echo as u64);
    if started.is_err() {
        drop(unsafe { Box::from_raw(echo) });
    }
    started.map(drop)
}
