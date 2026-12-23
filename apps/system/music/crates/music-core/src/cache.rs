use std::collections::HashMap;
use std::convert::Infallible;
use std::fs::{self, File};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::SystemTime;

use rikka_sync::Mutex;
use rikka_worker::{Stop, Worker};

use crate::error::{Error, Result};

const SPOOLS: &str = ".spool";
const HIDDEN: char = '.';
const WORKER: &str = "rikka-music-cache";

static SPOOLED: AtomicU64 = AtomicU64::new(0);

#[derive(Clone)]
pub struct AudioCache {
    inner: Arc<Inner>,
}

struct Inner {
    shared: Arc<Shared>,
    worker: Option<Worker<Waker>>,
}

struct Shared {
    root: PathBuf,
    limit: AtomicU64,
    index: Mutex<Index>,
}

enum Wake {
    Settle,
    Stop,
}

struct Waker(Sender<Wake>);

impl Stop for Waker {
    fn stop(&self) {
        let _ = self.0.send(Wake::Stop);
    }
}

#[derive(Default)]
struct Index {
    held: HashMap<PathBuf, Held>,
    total: u64,
}

#[derive(Clone, Copy)]
struct Held {
    size: u64,
    used: SystemTime,
}

#[derive(Clone, Debug)]
pub struct ProviderCache {
    cache: AudioCache,
    folder: PathBuf,
    spools: PathBuf,
}

struct CacheEntry {
    path: PathBuf,
    size: u64,
    used: SystemTime,
}

impl std::fmt::Debug for AudioCache {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("AudioCache")
            .field("root", &self.inner.shared.root)
            .field("limit", &self.limit())
            .finish_non_exhaustive()
    }
}

impl Index {
    fn replace(&mut self, found: Vec<CacheEntry>) {
        self.held = found
            .into_iter()
            .map(|entry| {
                (
                    entry.path,
                    Held {
                        size: entry.size,
                        used: entry.used,
                    },
                )
            })
            .collect();
        self.total = self.held.values().map(|held| held.size).sum();
    }

    fn record(&mut self, path: PathBuf, size: u64, used: SystemTime) {
        if let Some(old) = self.held.insert(path, Held { size, used }) {
            self.total = self.total.saturating_sub(old.size);
        }
        self.total = self.total.saturating_add(size);
    }

    fn touch(&mut self, path: &Path, used: SystemTime) {
        if let Some(held) = self.held.get_mut(path) {
            held.used = used;
        }
    }

    fn forget(&mut self, path: &Path) {
        if let Some(old) = self.held.remove(path) {
            self.total = self.total.saturating_sub(old.size);
        }
    }

    fn clear(&mut self) {
        self.held.clear();
        self.total = 0;
    }

    fn victims(&self, limit: u64) -> Vec<PathBuf> {
        if self.total <= limit {
            return Vec::new();
        }
        let mut oldest: Vec<(&PathBuf, &Held)> = self.held.iter().collect();
        oldest.sort_by_key(|(_, held)| held.used);
        let mut total = self.total;
        let mut victims = Vec::new();
        for (path, held) in oldest {
            if total <= limit {
                break;
            }
            total = total.saturating_sub(held.size);
            victims.push(path.clone());
        }
        victims
    }
}

impl Shared {
    fn limit(&self) -> u64 {
        self.limit.load(Ordering::Relaxed)
    }

    fn rescan(&self) {
        let mut index = self.index.lock();
        index.replace(entries(&self.root));
    }

    fn overflowing(&self) -> bool {
        self.index.lock().total > self.limit()
    }

    fn evict(&self) -> u64 {
        let victims = self.index.lock().victims(self.limit());
        for victim in victims {
            match fs::remove_file(&victim) {
                Err(error) if error.kind() != ErrorKind::NotFound => {
                    tracing::debug!("failed to evict {}: {error}", victim.display());
                }
                _ => self.index.lock().forget(&victim),
            }
        }
        self.index.lock().total
    }
}

fn start(shared: &Arc<Shared>) -> Option<Worker<Waker>> {
    let (wakes, queue) = mpsc::channel();
    let shared = Arc::clone(shared);
    Worker::spawn(WORKER, Waker(wakes), move || {
        Ok::<_, Infallible>(move || serve(&shared, &queue))
    })
    .map_err(|error| tracing::warn!("failed to start the audio cache worker: {error}"))
    .ok()
}

fn serve(shared: &Shared, queue: &Receiver<Wake>) {
    shared.rescan();
    shared.evict();
    while let Ok(Wake::Settle) = queue.recv() {
        while let Ok(wake) = queue.try_recv() {
            if matches!(wake, Wake::Stop) {
                return;
            }
        }
        shared.evict();
    }
}

impl AudioCache {
    #[must_use]
    pub fn open(root: impl Into<PathBuf>, limit: u64) -> AudioCache {
        let shared = Arc::new(Shared {
            root: root.into(),
            limit: AtomicU64::new(limit),
            index: Mutex::new(Index::default()),
        });
        sweep(&shared.root.join(SPOOLS));
        let worker = start(&shared);
        if worker.is_none() {
            shared.rescan();
            shared.evict();
        }
        AudioCache {
            inner: Arc::new(Inner { shared, worker }),
        }
    }

    #[must_use]
    pub fn for_provider(&self, slug: &str) -> ProviderCache {
        let name = file_name(slug);
        ProviderCache {
            cache: self.clone(),
            folder: self.inner.shared.root.join(&name),
            spools: self.inner.shared.root.join(SPOOLS).join(name),
        }
    }

    #[must_use]
    pub fn limit(&self) -> u64 {
        self.inner.shared.limit()
    }

    pub fn set_limit(&self, bytes: u64) {
        self.inner.shared.limit.store(bytes, Ordering::Relaxed);
        self.prune();
    }

    #[must_use]
    pub fn prune_and_measure(&self) -> u64 {
        self.inner.shared.rescan();
        self.inner.shared.evict()
    }

    pub fn clear(&self) -> Result<()> {
        let entries = match fs::read_dir(&self.inner.shared.root) {
            Ok(entries) => entries,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(disk(error)),
        };
        for entry in entries.flatten() {
            if hidden(&entry.file_name()) {
                continue;
            }
            let path = entry.path();
            let removed = match entry.file_type().map(|kind| kind.is_dir()) {
                Ok(true) => fs::remove_dir_all(&path),
                _ => fs::remove_file(&path),
            };
            removed.map_err(disk)?;
        }
        self.inner.shared.index.lock().clear();
        Ok(())
    }

    pub fn prune(&self) {
        let woken = self
            .inner
            .worker
            .as_ref()
            .is_some_and(|worker| worker.handle().0.send(Wake::Settle).is_ok());
        if !woken {
            self.inner.shared.evict();
        }
    }
}

impl ProviderCache {
    #[must_use]
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    #[must_use]
    pub fn find(&self, key: &str) -> Option<PathBuf> {
        let path = self.folder.join(file_name(key));
        touch(&path).ok()?;
        self.cache
            .inner
            .shared
            .index
            .lock()
            .touch(&path, SystemTime::now());
        Some(path)
    }

    pub fn insert(&self, key: &str, staged: &Path) -> Result<()> {
        if self.cache.limit() == 0 {
            return fs::remove_file(staged).map_err(disk);
        }
        fs::create_dir_all(&self.folder).map_err(disk)?;
        let path = self.folder.join(file_name(key));
        if fs::rename(staged, &path).is_err() {
            fs::copy(staged, &path).map_err(disk)?;
            fs::remove_file(staged).map_err(disk)?;
        }
        touch(&path).map_err(disk)?;
        let size = fs::metadata(&path).map_err(disk)?.len();
        let shared = &self.cache.inner.shared;
        shared.index.lock().record(path, size, SystemTime::now());
        if shared.overflowing() {
            self.cache.prune();
        }
        Ok(())
    }

    pub fn spool(&self) -> Result<PathBuf> {
        let folder = self.spools.join(format!(
            "{}-{}",
            std::process::id(),
            SPOOLED.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&folder).map_err(disk)?;
        Ok(folder)
    }

    pub fn prune(&self) {
        self.cache.prune();
    }
}

fn file_name(key: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut name = String::with_capacity(key.len());
    for byte in key.bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' => name.push(char::from(byte)),
            _ => {
                name.push('_');
                name.push(char::from(HEX[usize::from(byte >> 4)]));
                name.push(char::from(HEX[usize::from(byte & 0x0f)]));
            }
        }
    }
    if name.starts_with(HIDDEN) {
        name.replace_range(..1, "_2e");
    }
    name
}

fn hidden(name: &std::ffi::OsStr) -> bool {
    name.to_str().is_none_or(|name| name.starts_with(HIDDEN))
}

fn touch(path: &Path) -> std::io::Result<()> {
    File::options()
        .write(true)
        .open(path)?
        .set_modified(SystemTime::now())
}

fn entries(root: &Path) -> Vec<CacheEntry> {
    let mut cache_entries = Vec::new();
    let mut folders = vec![root.to_owned()];
    while let Some(folder) = folders.pop() {
        let Ok(entries) = fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            if hidden(&entry.file_name()) {
                continue;
            }
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            if metadata.is_dir() {
                folders.push(entry.path());
                continue;
            }
            let modified = metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            let accessed = metadata.accessed().unwrap_or(modified);
            cache_entries.push(CacheEntry {
                path: entry.path(),
                size: metadata.len(),
                used: modified.max(accessed),
            });
        }
    }
    cache_entries
}

fn sweep(spools: &Path) {
    let Ok(providers) = fs::read_dir(spools) else {
        return;
    };
    for provider in providers.flatten() {
        let Ok(entries) = fs::read_dir(provider.path()) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let owner = name
                .to_str()
                .and_then(|name| name.split_once('-'))
                .map(|(pid, _)| pid);
            let is_orphaned = owner.is_none_or(|pid| !Path::new("/proc").join(pid).exists());
            if is_orphaned {
                let _ = fs::remove_dir_all(entry.path());
            }
        }
    }
}

fn disk(error: impl std::fmt::Display) -> Error {
    Error::Disk(error.to_string())
}
