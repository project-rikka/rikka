use rikka_sync::{Condvar, Mutex, MutexGuard};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::ops::Range;
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use music_core::{Error, Result};
use rikka_audio_decode::StreamReader;
use tokio::sync::Notify;

const ABANDONED: &str = "the download was abandoned";

pub struct Spool {
    writer: File,
    reader: File,
    path: PathBuf,
    appended: u64,
    shared: Arc<Shared>,
}

pub struct Stored {
    file: File,
    position: u64,
    shared: Arc<Shared>,
}

#[derive(Clone, Debug)]
pub(crate) struct Demand(Arc<Shared>);

#[derive(Debug, Default)]
struct Shared {
    progress: Mutex<Progress>,
    changed: Condvar,
    starved: Notify,
}

#[derive(Debug, Default)]
struct Progress {
    total: Option<u64>,
    filled: Filled,
    access: Access,
    reading: u64,
    starved: Option<u64>,
    served: Option<u64>,
    ending: Option<Ending>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Access {
    #[default]
    InOrder,
    Anywhere,
}

#[derive(Clone, Debug)]
enum Ending {
    Complete,
    Broken(String),
}

#[derive(Debug, Default)]
struct Filled(Vec<Range<u64>>);

impl Filled {
    fn add(&mut self, added: Range<u64>) {
        if added.is_empty() {
            return;
        }
        let first = self.0.partition_point(|held| held.end < added.start);
        let last = self.0.partition_point(|held| held.start <= added.end);
        let merged = match self.0.get(first..last) {
            Some([]) | None => added,
            Some(touching) => {
                let start = touching[0].start.min(added.start);
                let end = touching[touching.len() - 1].end.max(added.end);
                start..end
            }
        };
        self.0.splice(first..last, [merged]);
    }

    fn run_from(&self, at: u64) -> Option<u64> {
        let index = self.0.partition_point(|held| held.end <= at);
        self.0
            .get(index)
            .filter(|held| held.start <= at)
            .map(|held| held.end)
    }

    fn covers(&self, total: u64) -> bool {
        total == 0 || self.run_from(0).is_some_and(|end| end >= total)
    }

    fn held(&self) -> u64 {
        self.0.iter().map(|held| held.end - held.start).sum()
    }
}

impl Spool {
    pub fn create(path: &Path) -> Result<Spool> {
        let writer = File::create(path).map_err(disk)?;
        let reader = File::open(path).map_err(disk)?;
        Ok(Spool {
            writer,
            reader,
            path: path.to_owned(),
            appended: 0,
            shared: Arc::default(),
        })
    }

    pub fn begin(&mut self, total: Option<u64>) {
        self.shared.change(|progress| progress.total = total);
    }

    pub(crate) fn begin_anywhere(&mut self, total: u64) -> Result<()> {
        self.writer.set_len(total).map_err(disk)?;
        self.shared.change(|progress| {
            progress.total = Some(total);
            progress.access = Access::Anywhere;
        });
        Ok(())
    }

    pub fn write(&mut self, bytes: &[u8]) -> Result<()> {
        self.write_at(self.appended, bytes)?;
        self.appended += bytes.len() as u64;
        Ok(())
    }

    pub(crate) fn write_at(&mut self, offset: u64, bytes: &[u8]) -> Result<()> {
        if bytes.is_empty() {
            return Ok(());
        }
        self.writer.write_all_at(bytes, offset).map_err(disk)?;
        let end = offset + bytes.len() as u64;
        self.shared
            .change(|progress| progress.filled.add(offset..end));
        Ok(())
    }

    pub(crate) fn demand(&self) -> Demand {
        Demand(Arc::clone(&self.shared))
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub fn stored(&self) -> Result<Stored> {
        Ok(Stored {
            file: self.reader.try_clone().map_err(disk)?,
            position: 0,
            shared: Arc::clone(&self.shared),
        })
    }

    pub(crate) fn finish(&mut self) -> Result<()> {
        let short = {
            let mut progress = self.shared.progress();
            let total = *progress.total.get_or_insert(self.appended);
            (!progress.filled.covers(total)).then(|| (total, progress.filled.held()))
        };
        match short {
            Some((total, received)) => {
                let reason = format!("download ended after {received} of {total} bytes");
                self.end(Ending::Broken(reason.clone()));
                Err(Error::Unreadable(reason))
            }
            None => {
                self.end(Ending::Complete);
                Ok(())
            }
        }
    }

    pub(crate) fn fail(&mut self, reason: &str) {
        self.end(Ending::Broken(reason.to_owned()));
    }

    fn end(&mut self, ending: Ending) {
        self.shared.change(|progress| {
            progress.ending.get_or_insert(ending);
        });
    }
}

impl Drop for Spool {
    fn drop(&mut self) {
        self.end(Ending::Broken(ABANDONED.into()));
    }
}

impl std::fmt::Debug for Spool {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Spool")
            .field("path", &self.path)
            .field("progress", &*self.shared.progress())
            .finish_non_exhaustive()
    }
}

impl Demand {
    pub(crate) fn reading(&self) -> u64 {
        self.0.progress().reading
    }

    pub(crate) fn take_starved(&self) -> Option<u64> {
        let mut progress = self.0.progress();
        if progress.starved == progress.served {
            return None;
        }
        progress.served = progress.starved;
        progress.starved
    }

    pub(crate) async fn starved(&self) {
        self.0.starved.notified().await;
    }
}

impl Stored {
    pub fn whole(path: &Path) -> Result<Stored> {
        let file = File::open(path).map_err(disk)?;
        let total = file.metadata().map_err(disk)?.len();
        let mut filled = Filled::default();
        filled.add(0..total);
        Ok(Stored {
            file,
            position: 0,
            shared: Arc::new(Shared {
                progress: Mutex::new(Progress {
                    total: Some(total),
                    filled,
                    access: Access::Anywhere,
                    ending: Some(Ending::Complete),
                    ..Progress::default()
                }),
                changed: Condvar::new(),
                starved: Notify::new(),
            }),
        })
    }

    fn length(&self) -> io::Result<u64> {
        let progress = self
            .shared
            .until(|progress| progress.total.is_some() || progress.ending.is_some());
        match (&progress.ending, progress.total) {
            (_, Some(total)) => Ok(total),
            (Some(Ending::Complete), None) => Ok(progress.filled.held()),
            (Some(Ending::Broken(reason)), None) => Err(io::Error::other(reason.clone())),
            (None, None) => Err(io::Error::other(ABANDONED)),
        }
    }
}

impl Read for Stored {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let position = self.position;
        let available = {
            let mut progress = self.shared.progress();
            progress.reading = position;
            loop {
                if let Some(end) = progress.filled.run_from(position) {
                    break end - position;
                }
                if progress.total.is_some_and(|total| position >= total) {
                    return Ok(0);
                }
                match &progress.ending {
                    Some(Ending::Broken(reason)) => return Err(io::Error::other(reason.clone())),
                    Some(Ending::Complete) => return Ok(0),
                    None => {}
                }
                if progress.starved != Some(position) {
                    progress.starved = Some(position);
                    self.shared.starved.notify_one();
                }
                progress = self.shared.changed.wait(progress);
            }
        };
        let len = buf
            .len()
            .min(usize::try_from(available).unwrap_or(usize::MAX));
        let read = self.file.read_at(&mut buf[..len], position)?;
        self.position += read as u64;
        Ok(read)
    }
}

impl Seek for Stored {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let target = match to {
            SeekFrom::Start(offset) => Some(offset),
            SeekFrom::Current(delta) => self.position.checked_add_signed(delta),
            SeekFrom::End(delta) => self.length()?.checked_add_signed(delta),
        };
        let target = target.ok_or_else(|| io::Error::other("a seek before the start"))?;
        self.position = target;
        Ok(target)
    }
}

impl StreamReader for Stored {
    fn seekable_len(&self) -> Option<u64> {
        let progress = self.shared.progress();
        match (progress.access, &progress.ending) {
            (Access::Anywhere, _) => progress.total,
            (Access::InOrder, Some(Ending::Complete)) => Some(progress.filled.held()),
            (Access::InOrder, _) => None,
        }
    }
}

impl std::fmt::Debug for Stored {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Stored")
            .field("position", &self.position)
            .field("progress", &*self.shared.progress())
            .finish_non_exhaustive()
    }
}

impl Shared {
    fn progress(&self) -> MutexGuard<'_, Progress> {
        self.progress.lock()
    }

    fn change(&self, change: impl FnOnce(&mut Progress)) {
        change(&mut self.progress());
        self.changed.notify_all();
    }

    fn until(&self, ready: impl Fn(&Progress) -> bool) -> MutexGuard<'_, Progress> {
        self.changed
            .wait_while(self.progress(), |progress| !ready(progress))
    }
}

fn disk(error: io::Error) -> Error {
    Error::Disk(error.to_string())
}
