use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use files_core::{Location, Sorting, ViewMode};
use rikka_file_format::JsonFormat;
use rikka_sync::Mutex;
use rikka_text_file::Stamp;
use serde::{Deserialize, Serialize};

const FORMAT: JsonFormat = JsonFormat::new("rikka-folder-views");
const FILE: &str = "files/folder-views.json";
const LOCK_EXTENSION: &str = "lock";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FolderView {
    pub view: Option<ViewMode>,
    pub sorting: Option<Sorting>,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("failed to lock {}: {source}", path.display())]
    Lock {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("failed to keep the unreadable {}: {source}", path.display())]
    SetAside {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error(transparent)]
    File(#[from] rikka_file_format::Error),
}

#[derive(Debug)]
pub struct FolderViews {
    path: Option<PathBuf>,
    known: Mutex<Known>,
}

impl FolderViews {
    pub const REMEMBERED: usize = 1000;

    #[must_use]
    pub fn open() -> Self {
        let path = rikka_dirs::Paths::resolve()
            .inspect_err(|error| {
                tracing::warn!("folder views are not kept across runs: {error}");
            })
            .ok()
            .map(|paths| paths.state_dir().join(FILE));
        Self::new(path)
    }

    #[must_use]
    pub fn at(path: impl Into<PathBuf>) -> Self {
        Self::new(Some(path.into()))
    }

    fn new(path: Option<PathBuf>) -> Self {
        Self {
            path,
            known: Mutex::new(Known::default()),
        }
    }

    #[must_use]
    pub fn recall(&self, folder: &Location) -> FolderView {
        self.catch_up();
        self.known
            .lock()
            .folders
            .get(&key(folder))
            .map(Remembered::view)
            .unwrap_or_default()
    }

    pub fn choose_view(&self, folder: &Location, view: ViewMode) -> bool {
        self.choose(folder, |remembered| {
            remembered.view.replace(view) != Some(view)
        })
    }

    pub fn choose_sorting(&self, folder: &Location, sorting: Sorting) -> bool {
        self.choose(folder, |remembered| {
            remembered.sorting.replace(sorting) != Some(sorting)
        })
    }

    pub fn save(&self) -> Result<(), Error> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        let _locked = lock(path)?;
        if self.known.lock().is_saved() {
            return Ok(());
        }
        let on_disk = read(path).or_else(|error| set_aside(path, error))?;
        let (stored, revision) = {
            let mut known = self.known.lock();
            known.merge(on_disk.folders);
            known.forget_oldest();
            let stored = Stored {
                folders: known.folders.clone(),
            };
            (stored, known.revision)
        };
        FORMAT.save(path, &stored)?;
        let mut known = self.known.lock();
        known.read = stamp(path);
        known.saved = known.saved.max(revision);
        Ok(())
    }

    fn choose(&self, folder: &Location, change: impl FnOnce(&mut Remembered) -> bool) -> bool {
        self.catch_up();
        let mut known = self.known.lock();
        let chosen = known.next_choice();
        let remembered = known.folders.entry(key(folder)).or_default();
        if !change(remembered) {
            return false;
        }
        remembered.chosen = chosen;
        known.revision += 1;
        true
    }

    fn catch_up(&self) {
        let Some(path) = &self.path else {
            return;
        };
        let stamp = stamp(path);
        if self.known.lock().read == stamp {
            return;
        }
        let on_disk = read(path).unwrap_or_else(|error| {
            tracing::warn!("going without the folder views on disk: {error}");
            Stored::default()
        });
        let mut known = self.known.lock();
        known.merge(on_disk.folders);
        known.read = stamp;
    }
}

#[derive(Debug, Default)]
struct Known {
    folders: BTreeMap<String, Remembered>,
    read: Option<Stamp>,
    latest: u64,
    revision: u64,
    saved: u64,
}

impl Known {
    fn is_saved(&self) -> bool {
        self.saved == self.revision
    }

    fn next_choice(&mut self) -> u64 {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| {
                u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
            });
        self.latest = now.max(self.latest + 1);
        self.latest
    }

    fn merge(&mut self, theirs: BTreeMap<String, Remembered>) {
        for (folder, their) in theirs {
            self.latest = self.latest.max(their.chosen);
            match self.folders.get(&folder) {
                Some(ours) if ours.chosen >= their.chosen => {}
                _ => {
                    self.folders.insert(folder, their);
                }
            }
        }
    }

    fn forget_oldest(&mut self) {
        let Some(excess) = self.folders.len().checked_sub(FolderViews::REMEMBERED) else {
            return;
        };
        let mut by_age: Vec<(u64, String)> = self
            .folders
            .iter()
            .map(|(folder, remembered)| (remembered.chosen, folder.clone()))
            .collect();
        by_age.sort_unstable();
        for (_, folder) in by_age.into_iter().take(excess) {
            self.folders.remove(&folder);
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Remembered {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    view: Option<ViewMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sorting: Option<Sorting>,
    chosen: u64,
}

impl Remembered {
    fn view(&self) -> FolderView {
        FolderView {
            view: self.view,
            sorting: self.sorting,
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Stored {
    folders: BTreeMap<String, Remembered>,
}

fn key(folder: &Location) -> String {
    folder.unprivileged().as_str().to_owned()
}

fn lock(path: &Path) -> Result<File, Error> {
    let lock_path = path.with_extension(LOCK_EXTENSION);
    let failed = |source| Error::Lock {
        path: lock_path.clone(),
        source,
    };
    if let Some(folder) = lock_path.parent() {
        std::fs::create_dir_all(folder).map_err(failed)?;
    }
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&lock_path)
        .map_err(failed)?;
    file.lock().map_err(failed)?;
    Ok(file)
}

fn stamp(path: &Path) -> Option<Stamp> {
    Stamp::read(path)
        .inspect_err(|error| {
            tracing::warn!("failed to inspect {}: {error}", path.display());
        })
        .ok()
        .flatten()
}

fn read(path: &Path) -> Result<Stored, rikka_file_format::Error> {
    match FORMAT.load(path) {
        Err(rikka_file_format::Error::Read { source, .. })
            if source.kind() == io::ErrorKind::NotFound =>
        {
            Ok(Stored::default())
        }
        read => read,
    }
}

fn set_aside(path: &Path, unread: rikka_file_format::Error) -> Result<Stored, Error> {
    if matches!(unread, rikka_file_format::Error::Read { .. }) {
        return Err(unread.into());
    }
    let kept = rikka_fs::set_aside(path, &[]).map_err(|source| Error::SetAside {
        path: path.to_owned(),
        source,
    })?;
    if let Some(kept) = kept {
        tracing::warn!("kept the unreadable folder views in {}", kept.display());
    }
    Ok(Stored::default())
}
