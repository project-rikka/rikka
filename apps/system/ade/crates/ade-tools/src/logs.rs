use std::collections::HashSet;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rikka_fs::Retention;
use rikka_sync::Mutex;

use crate::unseen;

const EXTENSION: &str = "log";

const LONGEST: usize = 64 * 1024 * 1024;

const ALTOGETHER: u64 = 512 * 1024 * 1024;

const TRIES: usize = 64;

#[derive(Clone, Debug)]
pub(crate) struct Logs {
    folder: PathBuf,
    root: PathBuf,
    retention: Retention,
    live: Arc<Mutex<HashSet<PathBuf>>>,
}

impl Logs {
    pub(crate) fn new(root: &Path, retain: usize) -> Logs {
        Logs {
            folder: root.join(unseen::TEMPORARY),
            root: root.to_owned(),
            retention: Retention {
                files: retain.max(1),
                bytes: ALTOGETHER,
            },
            live: Arc::new(Mutex::new(HashSet::new())),
        }
    }

    pub(crate) fn open(&self, named: &str) -> Option<Log> {
        unseen::make(&self.folder).ok()?;

        let stamp = jiff::ZonedDateTime::now().strftime("%Y%m%d-%H%M%S");
        let stem = format!("{stamp}-{named}");
        let (at, file) = rikka_fs::create_unused((0..TRIES).map(|nth| {
            self.folder.join(match nth {
                0 => format!("{stem}.{EXTENSION}"),
                nth => format!("{stem}-{nth}.{EXTENSION}"),
            })
        }))
        .ok()?;

        self.live.lock().insert(at.clone());
        self.prune();
        let display_path = at.strip_prefix(&self.root).unwrap_or(&at);
        let display_path = display_path.display().to_string();
        Some(Log::new(file, at, display_path, Arc::clone(&self.live)))
    }

    fn prune(&self) {
        let live = self.live.lock().clone();
        let is_log = |path: &Path| path.extension().is_some_and(|end| end == EXTENSION);
        if let Err(error) = self
            .retention
            .enforce(&self.folder, is_log, |path| live.contains(path))
        {
            tracing::debug!(%error, "failed to remove old logs");
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Log {
    at: PathBuf,
    display_path: String,
    writing: Arc<Mutex<Writing>>,
}

#[derive(Debug)]
struct Writing {
    file: Option<File>,
    bytes_written: usize,
    at: PathBuf,
    live: Arc<Mutex<HashSet<PathBuf>>>,
}

impl Log {
    fn new(
        file: File,
        at: PathBuf,
        display_path: String,
        live: Arc<Mutex<HashSet<PathBuf>>>,
    ) -> Log {
        Log {
            display_path,
            writing: Arc::new(Mutex::new(Writing {
                file: Some(file),
                bytes_written: 0,
                at: at.clone(),
                live,
            })),
            at,
        }
    }

    pub(crate) fn path(&self) -> &Path {
        &self.at
    }

    pub(crate) fn display_path(&self) -> &str {
        &self.display_path
    }

    pub(crate) fn bytes(&self) -> usize {
        self.writing.lock().bytes_written
    }

    pub(crate) fn wrote(&self, bytes: &[u8]) {
        self.writing.lock().wrote(bytes);
    }

    pub(crate) fn forget(&self) {
        self.writing.lock().file = None;
        let _ = std::fs::remove_file(&self.at);
    }
}

impl Writing {
    fn wrote(&mut self, bytes: &[u8]) {
        let Some(file) = &mut self.file else {
            return;
        };

        let room = LONGEST.saturating_sub(self.bytes_written);
        let length = room.min(bytes.len());
        if file.write_all(&bytes[..length]).is_err() {
            self.file = None;
            return;
        }
        self.bytes_written += length;

        if length < bytes.len() {
            let cut = cut();
            if file.write_all(cut.as_bytes()).is_ok() {
                self.bytes_written += cut.len();
            }
            self.file = None;
        }
    }
}

impl Drop for Writing {
    fn drop(&mut self) {
        self.live.lock().remove(&self.at);
    }
}

fn cut() -> String {
    format!("\n… [nothing past {LONGEST} bytes was kept] …\n")
}
