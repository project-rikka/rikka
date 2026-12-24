use std::io::{BufRead as _, BufReader};
use std::os::fd::{AsFd as _, BorrowedFd, OwnedFd};
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use rikka_activation::{Handover, Role};
use rikka_session::environment::{BUS_ADDRESS_ENV, SESSION_VARIABLES};
use rustix::process::{Pid, PidfdFlags, Signal, pidfd_open, pidfd_send_signal};

use crate::config::{Files, Keyring};
use crate::error::{Error, Result};
use crate::socket::{BusSocket, unix_address};

const DAEMON: &str = "dbus-daemon";

const KEYRING: &str = "rikka-keyring";

const SOCKET: &str = "bus";

const RUNTIME_BUS: &str = "bus";

const HANDED_ADDRESS: &str = "--address=systemd:";

#[derive(Debug)]
pub struct PrivateBus {
    daemon: Daemon,
    address: String,
    _files: Files,
    _socket: Option<BusSocket>,
}

impl PrivateBus {
    pub fn builder(folder: impl Into<PathBuf>) -> Builder {
        Builder {
            folder: folder.into(),
            programs: None,
            keyring_bus: None,
        }
    }

    #[must_use]
    pub fn address(&self) -> &str {
        &self.address
    }

    #[must_use]
    pub fn as_pidfd(&self) -> BorrowedFd<'_> {
        self.daemon.pidfd.as_fd()
    }
}

#[derive(Debug)]
#[must_use]
pub struct Builder {
    folder: PathBuf,
    programs: Option<PathBuf>,
    keyring_bus: Option<String>,
}

impl Builder {
    pub fn programs(mut self, prefix: impl Into<PathBuf>) -> Self {
        self.programs = Some(prefix.into());
        self
    }

    pub fn keyring_bus(mut self, address: impl Into<String>) -> Self {
        self.keyring_bus = Some(address.into());
        self
    }

    pub fn start(self) -> Result<PrivateBus> {
        create_folder(&self.folder)?;
        let socket = BusSocket::bind(self.folder.join(SOCKET))?;
        let mut bus = self.serve(&socket)?;
        bus._socket = Some(socket);
        Ok(bus)
    }

    pub fn serve(self, socket: &BusSocket) -> Result<PrivateBus> {
        let program = rikka_open::find(DAEMON).ok_or(Error::Missing(DAEMON))?;
        create_folder(&self.folder)?;
        let keyring = match self.keyring() {
            Ok(keyring) => Some(keyring),
            Err(error) => {
                tracing::warn!(%error, "the private session bus reaches no keyring");
                None
            }
        };
        let files = Files::write(
            &self.folder,
            &program,
            self.programs.as_deref(),
            keyring.as_ref(),
        )?;

        let mut command = Command::new(&program);
        rikka_open_files::restore_limit(&mut command)
            .arg("--nofork")
            .arg("--print-address=1")
            .arg(HANDED_ADDRESS)
            .arg(format!("--config-file={}", files.config().display()))
            .stdin(Stdio::null())
            .stdout(Stdio::piped());
        for name in SESSION_VARIABLES {
            command.env_remove(name);
        }
        unsafe {
            command.pre_exec(|| {
                rustix::process::set_parent_process_death_signal(Some(Signal::TERM))?;
                Ok(())
            });
        }
        let child = Handover::new()
            .socket(Role::Bus, socket.listener().as_fd())
            .and_then(|handover| handover.spawn(command))
            .map_err(Error::Spawn)?;
        let mut daemon = Daemon::watch(child)?;
        let address = daemon.read_address()?;
        tracing::info!("private session bus at {address}");
        Ok(PrivateBus {
            daemon,
            address,
            _files: files,
            _socket: None,
        })
    }

    fn keyring(&self) -> Result<Keyring> {
        let program = self
            .programs
            .as_ref()
            .map(|prefix| prefix.join("bin").join(KEYRING))
            .filter(|program| program.is_file())
            .or_else(|| rikka_open::find(KEYRING))
            .ok_or(Error::Missing(KEYRING))?;
        let bus = match &self.keyring_bus {
            Some(address) => address.clone(),
            None => session_bus()?,
        };
        Ok(Keyring { program, bus })
    }
}

#[derive(Debug)]
struct Daemon {
    child: Child,
    pidfd: OwnedFd,
}

impl Daemon {
    fn watch(mut child: Child) -> Result<Daemon> {
        match pidfd_open(Pid::from_child(&child), PidfdFlags::empty()) {
            Ok(pidfd) => Ok(Daemon { child, pidfd }),
            Err(error) => {
                if let Err(error) = child.kill().and_then(|()| child.wait().map(drop)) {
                    tracing::warn!(%error, "failed to stop an unwatched private session bus");
                }
                Err(Error::Spawn(error.into()))
            }
        }
    }

    fn read_address(&mut self) -> Result<String> {
        let mut address = String::new();
        let read = self
            .child
            .stdout
            .take()
            .map(|printed| BufReader::new(printed).read_line(&mut address));
        let address = address.trim();
        if !address.is_empty() {
            return Ok(address.to_owned());
        }
        Err(Error::NoAddress(match read {
            Some(Err(error)) => error.to_string(),
            _ => match self.child.wait() {
                Ok(ended) => ended.to_string(),
                Err(error) => error.to_string(),
            },
        }))
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        if let Err(error) = pidfd_send_signal(&self.pidfd, Signal::TERM)
            && error != rustix::io::Errno::SRCH
        {
            tracing::warn!(%error, "failed to stop a private session bus");
        }
        if let Err(error) = self.child.wait() {
            tracing::warn!(%error, "failed to reap a private session bus");
        }
    }
}

fn create_folder(folder: &Path) -> Result<()> {
    std::fs::create_dir_all(folder).map_err(|source| Error::Write {
        path: folder.to_path_buf(),
        source,
    })
}

fn session_bus() -> Result<String> {
    if let Some(address) = std::env::var(BUS_ADDRESS_ENV)
        .ok()
        .filter(|address| !address.is_empty())
    {
        return Ok(address);
    }
    rikka_dirs::runtime_dir()
        .map(|folder| unix_address(&folder.join(RUNTIME_BUS)))
        .ok_or(Error::NoSessionBus)
}
