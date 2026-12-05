use std::ffi::{CString, OsStr, OsString};
use std::io;
use std::os::fd::{AsRawFd, BorrowedFd, OwnedFd, RawFd};
use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};

use rustix::fs::{Access, Mode, OFlags};
use rustix::io::fcntl_dupfd_cloexec;

use crate::protocol::{
    FIRST_FD, LISTEN_FDNAMES, LISTEN_FDS, LISTEN_PID, NAME_SEPARATOR, VARIABLES,
};
use crate::role::Role;

const PID_DIGITS: usize = 20;

const NULL_DEVICE: &str = "/dev/null";

#[derive(Debug, Default)]
pub struct Handover {
    sockets: Vec<(Role, OwnedFd)>,
}

impl Handover {
    #[must_use]
    pub fn new() -> Handover {
        Handover::default()
    }

    pub fn socket(mut self, role: Role, socket: BorrowedFd<'_>) -> io::Result<Handover> {
        self.sockets.push((role, socket.try_clone_to_owned()?));
        Ok(self)
    }

    pub fn spawn(self, mut command: Command) -> io::Result<Child> {
        let count = RawFd::try_from(self.sockets.len())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "too many sockets"))?;
        let beyond = FIRST_FD + count;
        let mut placed = Vec::with_capacity(self.sockets.len());
        for (target, (_, socket)) in (FIRST_FD..beyond).zip(&self.sockets) {
            placed.push((fcntl_dupfd_cloexec(socket, beyond)?, target));
        }
        let names: Vec<&str> = self.sockets.iter().map(|(role, _)| role.name()).collect();
        let environment = environment_of(&command, count, &names.join(&NAME_SEPARATOR.to_string()));
        let program = resolve(command.get_program(), &environment)?;
        let mut exec = Exec::new(&program, &command, &environment)?;

        let reserved = Reserved::range(FIRST_FD, beyond)?;
        unsafe {
            command.pre_exec(move || exec.run(&placed));
        }
        let spawned = command.spawn();
        drop(reserved);
        spawned
    }
}

struct Exec {
    program: CString,
    _arguments: Vec<CString>,
    _variables: Vec<CString>,
    pid: Vec<u8>,
    argv: Vec<*const libc::c_char>,
    envp: Vec<*const libc::c_char>,
}

unsafe impl Send for Exec {}

unsafe impl Sync for Exec {}

impl Exec {
    fn new(
        program: &Path,
        command: &Command,
        environment: &[(OsString, OsString)],
    ) -> io::Result<Exec> {
        let program = c_string(program.as_os_str().as_bytes().to_vec())?;
        let arguments = std::iter::once(command.get_program())
            .chain(command.get_args())
            .map(|argument| c_string(argument.as_bytes().to_vec()))
            .collect::<io::Result<Vec<CString>>>()?;
        let variables = environment
            .iter()
            .map(|(name, value)| {
                let mut assignment = name.clone().into_vec();
                assignment.push(b'=');
                assignment.extend_from_slice(value.as_bytes());
                c_string(assignment)
            })
            .collect::<io::Result<Vec<CString>>>()?;
        let mut pid = format!("{LISTEN_PID}=").into_bytes();
        pid.resize(pid.len() + PID_DIGITS + 1, 0);

        let argv = arguments
            .iter()
            .map(|argument| argument.as_ptr())
            .chain(std::iter::once(std::ptr::null()))
            .collect();
        let envp = variables
            .iter()
            .map(|variable| variable.as_ptr())
            .chain([pid.as_ptr().cast(), std::ptr::null()])
            .collect();
        Ok(Exec {
            program,
            _arguments: arguments,
            _variables: variables,
            pid,
            argv,
            envp,
        })
    }

    fn run(&mut self, placed: &[(OwnedFd, RawFd)]) -> io::Result<()> {
        for (socket, target) in placed {
            if unsafe { libc::dup2(socket.as_raw_fd(), *target) } < 0 {
                return Err(io::Error::last_os_error());
            }
        }
        let prefix = LISTEN_PID.len() + 1;
        write_decimal(&mut self.pid[prefix..], std::process::id());
        unsafe {
            libc::execve(
                self.program.as_ptr(),
                self.argv.as_ptr(),
                self.envp.as_ptr(),
            )
        };
        Err(io::Error::last_os_error())
    }
}

struct Reserved {
    _held: Vec<OwnedFd>,
}

impl Reserved {
    fn range(first: RawFd, beyond: RawFd) -> io::Result<Reserved> {
        let null = rustix::fs::open(NULL_DEVICE, OFlags::RDONLY | OFlags::CLOEXEC, Mode::empty())?;
        let mut held = Vec::new();
        for number in first..beyond {
            if unsafe { libc::fcntl(number, libc::F_GETFD) } >= 0 {
                continue;
            }
            held.push(fcntl_dupfd_cloexec(&null, number)?);
        }
        Ok(Reserved { _held: held })
    }
}

fn write_decimal(buffer: &mut [u8], mut value: u32) {
    let mut digits = [0_u8; 10];
    let mut length = 0;
    loop {
        digits[length] = b'0' + u8::try_from(value % 10).unwrap_or(0);
        length += 1;
        value /= 10;
        if value == 0 {
            break;
        }
    }
    for (slot, digit) in buffer.iter_mut().zip(digits[..length].iter().rev()) {
        *slot = *digit;
    }
    if let Some(end) = buffer.get_mut(length) {
        *end = 0;
    }
}

fn environment_of(command: &Command, count: RawFd, names: &str) -> Vec<(OsString, OsString)> {
    let mut environment: Vec<(OsString, OsString)> = std::env::vars_os()
        .filter(|(name, _)| !VARIABLES.iter().any(|listen| name == listen))
        .collect();
    for (name, value) in command.get_envs() {
        environment.retain(|(existing, _)| existing != name);
        if let Some(value) = value {
            environment.push((name.to_owned(), value.to_owned()));
        }
    }
    environment.push((LISTEN_FDS.into(), count.to_string().into()));
    environment.push((LISTEN_FDNAMES.into(), names.into()));
    environment
}

fn resolve(program: &OsStr, environment: &[(OsString, OsString)]) -> io::Result<PathBuf> {
    if program.as_bytes().contains(&b'/') {
        return Ok(PathBuf::from(program));
    }
    let search = environment
        .iter()
        .find(|(name, _)| name == "PATH")
        .map(|(_, value)| value.clone())
        .unwrap_or_default();
    std::env::split_paths(&search)
        .map(|directory| directory.join(program))
        .find(|candidate| {
            candidate.is_file() && rustix::fs::access(candidate, Access::EXEC_OK).is_ok()
        })
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!("no {} on PATH", program.to_string_lossy()),
            )
        })
}

fn c_string(bytes: Vec<u8>) -> io::Result<CString> {
    CString::new(bytes).map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))
}
