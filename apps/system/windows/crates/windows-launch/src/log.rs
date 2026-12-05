use std::collections::VecDeque;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read as _, Seek as _, SeekFrom};
use std::os::fd::{AsFd, BorrowedFd};
use std::path::{Path, PathBuf};

use jiff::Timestamp;
use rikka_watch::{Event, Reach, Watches};

use crate::error::{Result, io};
use crate::label::Label;

pub(crate) const KEPT_LOGS: usize = 20;

const LOG_EXTENSION: &str = "log";

const MAX_LINE_BYTES: usize = 64 * 1024;

const READ_CHUNK: usize = 64 * 1024;

pub(crate) fn create(root: &Path, label: &Label, started: Timestamp) -> Result<(PathBuf, File)> {
    let folder = root.join(label.as_str());
    fs::create_dir_all(&folder).map_err(io("create", &folder))?;
    let name = format!(
        "{}-{:09}.{LOG_EXTENSION}",
        started.strftime("%Y%m%dT%H%M%S"),
        started.subsec_nanosecond()
    );
    let path = folder.join(name);
    let file = OpenOptions::new()
        .create_new(true)
        .append(true)
        .open(&path)
        .map_err(io("create", &path))?;
    prune(&folder)?;
    Ok((path, file))
}

pub(crate) fn newest_first(root: &Path, label: &Label) -> Result<Vec<PathBuf>> {
    let folder = root.join(label.as_str());
    if !folder.is_dir() {
        return Ok(Vec::new());
    }
    let mut logs = oldest_first(&folder)?;
    logs.reverse();
    logs.truncate(KEPT_LOGS);
    Ok(logs)
}

fn oldest_first(folder: &Path) -> Result<Vec<PathBuf>> {
    let mut logs: Vec<PathBuf> = fs::read_dir(folder)
        .map_err(io("read", folder))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == LOG_EXTENSION)
        })
        .collect();
    logs.sort();
    Ok(logs)
}

fn prune(folder: &Path) -> Result<()> {
    let logs = oldest_first(folder)?;
    let excess = logs.len().saturating_sub(KEPT_LOGS);
    for old in &logs[..excess] {
        match fs::remove_file(old) {
            Err(error) if error.kind() != ErrorKind::NotFound => {
                return Err(io("remove", old)(error));
            }
            _ => {}
        }
    }
    Ok(())
}

#[derive(Debug)]
pub struct LogTail {
    path: PathBuf,
    file: File,
    watches: Watches,
    lines: VecDeque<String>,
    limit: usize,
    partial: Vec<u8>,
}

impl LogTail {
    pub fn open(path: impl Into<PathBuf>, limit: usize) -> Result<LogTail> {
        let path = path.into();
        let file = File::open(&path).map_err(io("open", &path))?;
        let mut watches = Watches::new()?;
        watches.watch(&path, Reach::Contents)?;
        let mut tail = LogTail {
            path,
            file,
            watches,
            lines: VecDeque::new(),
            limit: limit.max(1),
            partial: Vec::new(),
        };
        tail.read_appended()?;
        Ok(tail)
    }

    pub fn lines(&self) -> impl Iterator<Item = &str> {
        self.lines.iter().map(String::as_str)
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn update(&mut self) -> Result<usize> {
        let events = self.watches.read()?;
        let grew = events.iter().any(|event| match event {
            Event::Lost => true,
            Event::Changed(change) => change.path == self.path,
        });
        match grew {
            true => self.read_appended(),
            false => Ok(0),
        }
    }

    fn read_appended(&mut self) -> Result<usize> {
        let length = self
            .file
            .metadata()
            .map_err(io("inspect", &self.path))?
            .len();
        let position = self
            .file
            .stream_position()
            .map_err(io("read", &self.path))?;
        if length < position {
            self.file
                .seek(SeekFrom::Start(0))
                .map_err(io("read", &self.path))?;
            self.partial.clear();
        }
        let mut added = 0;
        let mut chunk = vec![0; READ_CHUNK];
        loop {
            let read = self.file.read(&mut chunk).map_err(io("read", &self.path))?;
            if read == 0 {
                return Ok(added);
            }
            for &byte in &chunk[..read] {
                if byte == b'\n' {
                    let line = String::from_utf8_lossy(&self.partial).into_owned();
                    self.partial.clear();
                    self.push(line);
                    added += 1;
                } else if self.partial.len() < MAX_LINE_BYTES {
                    self.partial.push(byte);
                }
            }
        }
    }

    fn push(&mut self, line: String) {
        if self.lines.len() == self.limit {
            self.lines.pop_front();
        }
        self.lines.push_back(line);
    }
}

impl AsFd for LogTail {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.watches.as_fd()
    }
}
