use std::ffi::OsStr;
use std::fs;
use std::io::{ErrorKind, Write as _};
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::process::{CommandExt as _, ExitStatusExt as _};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::time::{Duration, Instant, SystemTime};

use jiff::Timestamp;
use rikka_file_format::JsonFormat;
use rikka_sync::Mutex;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::io::{Errno, FdFlags, fcntl_setfd};
use rustix::process::{Pid, PidfdFlags, Signal, kill_process_group, pidfd_open};
use serde::{Deserialize, Serialize};
use windows_prefix::PrefixId;

use crate::error::{Error, Result, io, process};
use crate::label::Label;
use crate::log;
use crate::plan::Command;

pub const STOP_GRACE: Duration = Duration::from_secs(10);

const FORMAT: JsonFormat = JsonFormat::new("rikka-windows-session");

const SHELL: &str = "/bin/sh";

const SUPERVISOR_NAME: &str = "rikka-windows-session";

const SUPERVISOR: &str = "status=$1\nshift\ntrap : TERM INT HUP\n\"$@\"\ncode=$?\nprintf '%s\\n' \"$code\" > \"$status\"\nexit \"$code\"\n";

const RECORD_EXTENSION: &str = "json";

const STATUS_EXTENSION: &str = "status";

const START_TIME_FIELD: usize = 19;

static SPAWNING: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SessionId(String);

impl SessionId {
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exit {
    Code(i32),
    Signal(i32),
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ended {
    pub exit: Exit,
    pub play_time: Duration,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    pid: i32,
    start_ticks: u64,
    started: String,
    label: String,
    prefix: String,
    log: PathBuf,
}

#[derive(Clone, Debug)]
pub struct Supervisor {
    sessions: PathBuf,
    logs: PathBuf,
}

#[derive(Debug)]
pub struct Session {
    id: SessionId,
    pid: i32,
    label: Label,
    prefix: PrefixId,
    log: PathBuf,
    started: Timestamp,
    record: PathBuf,
    status: PathBuf,
    pidfd: Option<OwnedFd>,
    child: Option<Child>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Listing {
    Listed,
    Hidden,
}

impl Supervisor {
    pub fn open() -> Result<Supervisor> {
        let runtime = rikka_dirs::runtime_dir().ok_or(Error::NoRuntimeDir)?;
        let paths = rikka_dirs::Paths::resolve()?;
        Ok(Supervisor::new(
            runtime.join("rikka-windows").join("sessions"),
            paths.state_dir().join("windows").join("logs"),
        ))
    }

    #[must_use]
    pub fn new(sessions: impl Into<PathBuf>, logs: impl Into<PathBuf>) -> Supervisor {
        Supervisor {
            sessions: sessions.into(),
            logs: logs.into(),
        }
    }

    pub fn sessions(&self) -> Result<Vec<Session>> {
        let entries = match fs::read_dir(&self.sessions) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(io("read", &self.sessions)(error)),
            Ok(entries) => entries,
        };
        let mut sessions = Vec::new();
        for entry in entries {
            let path = entry.map_err(io("read", &self.sessions))?.path();
            if path.extension() != Some(OsStr::new(RECORD_EXTENSION)) {
                continue;
            }
            match self.attach(&path) {
                Ok(session) => sessions.push(session),
                Err(error) => {
                    tracing::warn!(%error, path = %path.display(), "discarding unreadable session record");
                    remove_quietly(&path);
                }
            }
        }
        sessions.sort_by_key(|session| session.started);
        Ok(sessions)
    }

    pub fn logs(&self, label: &Label) -> Result<Vec<PathBuf>> {
        log::newest_first(&self.logs, label)
    }

    pub fn latest_log(&self, label: &Label) -> Result<Option<PathBuf>> {
        Ok(self.logs(label)?.into_iter().next())
    }

    pub fn is_running(&self, prefix: &PrefixId) -> Result<bool> {
        Ok(self
            .sessions()?
            .iter()
            .any(|session| session.prefix == *prefix && session.pidfd.is_some()))
    }

    pub(crate) fn spawn(
        &self,
        command: &Command,
        label: &Label,
        prefix: &PrefixId,
        held: &[BorrowedFd<'_>],
        listing: Listing,
    ) -> Result<Session> {
        fs::create_dir_all(&self.sessions).map_err(io("create", &self.sessions))?;
        let started = Timestamp::now();
        let id = SessionId(format!("{label}-{}", started.as_nanosecond()));
        let (log_path, mut log_file) = log::create(&self.logs, label, started)?;
        let mut header = format!("rikka-windows: {}", command.program.display());
        for argument in &command.args {
            header.push(' ');
            header.push_str(&argument.to_string_lossy());
        }
        header.push('\n');
        log_file
            .write_all(header.as_bytes())
            .map_err(io("write", &log_path))?;
        let record_path = self.sessions.join(format!("{}.{RECORD_EXTENSION}", id.0));
        let status_path = self.sessions.join(format!("{}.{STATUS_EXTENSION}", id.0));
        let output = log_file.try_clone().map_err(io("open", &log_path))?;

        let mut shell = std::process::Command::new(SHELL);
        shell
            .arg("-c")
            .arg(SUPERVISOR)
            .arg(SUPERVISOR_NAME)
            .arg(&status_path)
            .arg(&command.program)
            .args(&command.args)
            .env_clear()
            .envs(&command.env)
            .current_dir(&command.cwd)
            .stdin(Stdio::null())
            .stdout(output)
            .stderr(log_file)
            .process_group(0);
        let child = spawn_holding(&mut shell, held).map_err(|source| Error::Spawn {
            program: command.program.clone(),
            source,
        })?;
        let pid = i32::try_from(child.id()).expect("process ids fit an i32");
        let start_ticks = start_ticks(pid).ok_or(Error::Process {
            action: "inspect",
            pid,
            source: ErrorKind::NotFound.into(),
        })?;
        let pidfd = pidfd_open(Pid::from_child(&child), PidfdFlags::empty())
            .map_err(process("watch", pid))?;
        let record = Record {
            pid,
            start_ticks,
            started: started.to_string(),
            label: label.as_str().to_owned(),
            prefix: prefix.as_str().to_owned(),
            log: log_path.clone(),
        };
        if listing == Listing::Listed {
            FORMAT.save(&record_path, &record)?;
        }
        tracing::info!(session = id.0, pid, log = %log_path.display(), "windows program started");
        Ok(Session {
            id,
            pid,
            label: label.clone(),
            prefix: prefix.clone(),
            log: log_path,
            started,
            record: record_path,
            status: status_path,
            pidfd: Some(pidfd),
            child: Some(child),
        })
    }

    fn attach(&self, record_path: &Path) -> Result<Session> {
        let record: Record = FORMAT.load(record_path)?;
        let id = record_path
            .file_stem()
            .map(|stem| SessionId(stem.to_string_lossy().into_owned()))
            .expect("record files have a stem");
        let label = Label::new(record.label)?;
        let prefix = PrefixId::new(record.prefix)?;
        let started = record
            .started
            .parse::<Timestamp>()
            .map_err(|error| Error::Io {
                action: "read",
                path: record_path.to_owned(),
                source: std::io::Error::new(ErrorKind::InvalidData, error),
            })?;
        let pidfd = Pid::from_raw(record.pid)
            .and_then(|pid| pidfd_open(pid, PidfdFlags::empty()).ok())
            .filter(|_| start_ticks(record.pid) == Some(record.start_ticks));
        Ok(Session {
            status: self.sessions.join(format!("{}.{STATUS_EXTENSION}", id.0)),
            id,
            pid: record.pid,
            label,
            prefix,
            log: record.log,
            started,
            record: record_path.to_owned(),
            pidfd,
            child: None,
        })
    }
}

impl Session {
    #[must_use]
    pub fn id(&self) -> &SessionId {
        &self.id
    }

    #[must_use]
    pub fn pid(&self) -> i32 {
        self.pid
    }

    #[must_use]
    pub fn label(&self) -> &Label {
        &self.label
    }

    #[must_use]
    pub fn prefix(&self) -> &PrefixId {
        &self.prefix
    }

    #[must_use]
    pub fn log_path(&self) -> &Path {
        &self.log
    }

    #[must_use]
    pub fn started(&self) -> Timestamp {
        self.started
    }

    #[must_use]
    pub fn pidfd(&self) -> Option<BorrowedFd<'_>> {
        self.pidfd.as_ref().map(AsFd::as_fd)
    }

    pub fn wait(mut self) -> Result<Ended> {
        if let Some(pidfd) = &self.pidfd {
            wait_readable(pidfd, None).map_err(process("wait for", self.pid))?;
        }
        self.finish()
    }

    pub fn try_wait(&mut self) -> Result<Option<Ended>> {
        if let Some(pidfd) = &self.pidfd
            && !wait_readable(pidfd, Some(Duration::ZERO)).map_err(process("poll", self.pid))?
        {
            return Ok(None);
        }
        self.finish().map(Some)
    }

    pub fn stop(&self) -> Result<()> {
        let Some(pidfd) = &self.pidfd else {
            return Ok(());
        };
        let group = Pid::from_raw(self.pid).expect("session process ids are positive");
        if wait_readable(pidfd, Some(Duration::ZERO)).map_err(process("poll", self.pid))? {
            return Ok(());
        }
        signal_group(group, Signal::TERM, self.pid)?;
        if !wait_readable(pidfd, Some(STOP_GRACE)).map_err(process("wait for", self.pid))? {
            tracing::warn!(
                session = self.id.0,
                "windows program ignored the stop request"
            );
            signal_group(group, Signal::KILL, self.pid)?;
        }
        Ok(())
    }

    fn finish(&mut self) -> Result<Ended> {
        let exit = match self.child.take() {
            Some(mut child) => {
                let status = child.wait().map_err(|source| Error::Process {
                    action: "reap",
                    pid: self.pid,
                    source,
                })?;
                match (status.code(), status.signal()) {
                    (Some(code), _) => Exit::Code(code),
                    (None, Some(signal)) => Exit::Signal(signal),
                    (None, None) => Exit::Unknown,
                }
            }
            None => fs::read_to_string(&self.status)
                .ok()
                .and_then(|text| text.trim().parse().ok())
                .map_or(Exit::Unknown, Exit::Code),
        };
        let ended = fs::metadata(&self.status)
            .and_then(|metadata| metadata.modified())
            .unwrap_or_else(|_| SystemTime::now());
        let play_time = ended
            .duration_since(SystemTime::from(self.started))
            .unwrap_or_default();
        self.pidfd = None;
        remove_quietly(&self.record);
        remove_quietly(&self.status);
        tracing::info!(
            session = self.id.0,
            ?exit,
            ?play_time,
            "windows program ended"
        );
        Ok(Ended { exit, play_time })
    }
}

fn spawn_holding(
    command: &mut std::process::Command,
    held: &[BorrowedFd<'_>],
) -> std::io::Result<Child> {
    let _spawning = SPAWNING.lock();
    for fd in held {
        fcntl_setfd(fd, FdFlags::empty())?;
    }
    let spawned = command.spawn();
    for fd in held {
        fcntl_setfd(fd, FdFlags::CLOEXEC)?;
    }
    spawned
}

fn signal_group(group: Pid, signal: Signal, pid: i32) -> Result<()> {
    match kill_process_group(group, signal) {
        Ok(()) | Err(Errno::SRCH) => Ok(()),
        Err(errno) => Err(process("signal", pid)(errno)),
    }
}

fn wait_readable(fd: &OwnedFd, timeout: Option<Duration>) -> rustix::io::Result<bool> {
    let deadline = timeout.map(|timeout| Instant::now() + timeout);
    loop {
        let remaining = deadline.map(|deadline| {
            Timespec::try_from(deadline.saturating_duration_since(Instant::now()))
                .expect("waits fit a timespec")
        });
        let mut watched = [PollFd::new(fd, PollFlags::IN)];
        match poll(&mut watched, remaining.as_ref()) {
            Ok(ready) => return Ok(ready > 0),
            Err(Errno::INTR) => {}
            Err(errno) => return Err(errno),
        }
    }
}

fn start_ticks(pid: i32) -> Option<u64> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let (_, fields) = stat.rsplit_once(") ")?;
    fields
        .split_whitespace()
        .nth(START_TIME_FIELD)?
        .parse()
        .ok()
}

fn remove_quietly(path: &Path) {
    if let Err(error) = fs::remove_file(path)
        && error.kind() != ErrorKind::NotFound
    {
        tracing::warn!(%error, path = %path.display(), "failed to remove session file");
    }
}
