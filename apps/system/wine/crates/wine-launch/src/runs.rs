use std::collections::HashMap;
use std::fs::File;
use std::io::Write as _;
use std::os::fd::AsFd;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use rikka_file_format::JsonFormat;
use rikka_worker::wait_readable;
use rustix::fs::{FlockOperation, flock};
use rustix::process::{Pid, PidfdFlags, Signal, kill_process, pidfd_open};
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

const FORMAT: JsonFormat = JsonFormat::new("rikka-wine-run");
const EXTENSION: &str = "json";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Purpose {
    Program(String),
    Executable,
    Tool,
    Winetricks(Vec<String>),
    Prepare,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunRecord {
    pub bottle: String,
    pub purpose: Purpose,
    pub title: String,
    pub pid: u32,
    pub started: i64,
    pub log: PathBuf,
}

#[derive(Clone, Debug)]
pub struct Runs {
    folder: PathBuf,
}

#[derive(Debug)]
pub struct Registration {
    path: PathBuf,
    _lock: File,
}

impl Drop for Registration {
    fn drop(&mut self) {
        if let Err(error) = std::fs::remove_file(&self.path) {
            tracing::debug!(
                "failed to remove run record {}: {error}",
                self.path.display()
            );
        }
    }
}

impl Runs {
    #[must_use]
    pub fn new(folder: impl Into<PathBuf>) -> Runs {
        Runs {
            folder: folder.into(),
        }
    }

    #[must_use]
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    pub fn register(&self, record: &RunRecord) -> Result<Registration> {
        let io = |path: &Path| {
            let path = path.to_path_buf();
            move |source| Error::Io { path, source }
        };
        std::fs::create_dir_all(&self.folder).map_err(io(&self.folder))?;
        let path = self.folder.join(format!("{}.{EXTENSION}", record.pid));
        let hidden = self.folder.join(format!(".{}.{EXTENSION}", record.pid));
        let mut lock = File::create(&hidden).map_err(io(&hidden))?;
        flock(&lock, FlockOperation::LockExclusive).map_err(|errno| io(&hidden)(errno.into()))?;
        lock.write_all(FORMAT.encode(record)?.as_bytes())
            .map_err(io(&hidden))?;
        std::fs::rename(&hidden, &path).map_err(io(&path))?;
        Ok(Registration { path, _lock: lock })
    }

    #[must_use]
    pub fn list(&self) -> Vec<RunRecord> {
        let Ok(entries) = std::fs::read_dir(&self.folder) else {
            return Vec::new();
        };
        let mut records: Vec<RunRecord> = entries
            .filter_map(std::result::Result::ok)
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension()
                    .is_some_and(|extension| extension == EXTENSION)
                    && !path
                        .file_name()
                        .is_some_and(|name| name.to_string_lossy().starts_with('.'))
            })
            .filter_map(|path| live(&path))
            .collect();
        records.sort_by_key(|record| record.started);
        records
    }

    #[must_use]
    pub fn of_bottle(&self, bottle: &str) -> Vec<RunRecord> {
        self.list()
            .into_iter()
            .filter(|record| record.bottle == bottle)
            .collect()
    }
}

fn live(path: &Path) -> Option<RunRecord> {
    let file = File::open(path).ok()?;
    match flock(&file, FlockOperation::NonBlockingLockExclusive) {
        Ok(()) => {
            let _ = std::fs::remove_file(path);
            None
        }
        Err(_) => FORMAT.load(path).ok(),
    }
}

pub fn stop(record: &RunRecord, grace: Duration) {
    let Some(supervisor) = i32::try_from(record.pid).ok().and_then(Pid::from_raw) else {
        return;
    };
    let Ok(watched) = pidfd_open(supervisor, PidfdFlags::empty()) else {
        return;
    };
    signal_tree(supervisor, Signal::TERM);
    if !wait_readable(watched.as_fd(), Some(Instant::now() + grace)).unwrap_or(false) {
        signal_tree(supervisor, Signal::KILL);
    }
}

fn signal_tree(root: Pid, signal: Signal) {
    for pid in descendants(root) {
        if let Err(error) = kill_process(pid, signal) {
            tracing::debug!("failed to signal {}: {error}", pid.as_raw_pid());
        }
    }
}

pub(crate) fn descendants(root: Pid) -> Vec<Pid> {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    let mut children: HashMap<i32, Vec<i32>> = HashMap::new();
    for entry in entries.filter_map(std::result::Result::ok) {
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|name| name.parse::<i32>().ok())
        else {
            continue;
        };
        let Ok(stat) = std::fs::read_to_string(entry.path().join("stat")) else {
            continue;
        };
        let parent = stat
            .rfind(')')
            .and_then(|end| stat[end + 1..].split_whitespace().nth(1))
            .and_then(|parent| parent.parse::<i32>().ok());
        if let Some(parent) = parent {
            children.entry(parent).or_default().push(pid);
        }
    }
    let mut found = Vec::new();
    let mut frontier = vec![root.as_raw_pid()];
    while let Some(current) = frontier.pop() {
        if let Some(below) = children.remove(&current) {
            found.extend_from_slice(&below);
            frontier.extend(below);
        }
    }
    found.into_iter().filter_map(Pid::from_raw).collect()
}
