use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::SystemTime;

use animator_document::Scene;

const FOLDER: [&str; 2] = ["rikka-animator", "recovery"];
const LOCK: &str = "lock";
const CLAIMING: &str = "claiming";
const CLAIMS: u32 = 64;

static WINDOWS: AtomicU32 = AtomicU32::new(0);

fn folder() -> io::Result<PathBuf> {
    let state = rikka_dirs::state_home()
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no state folder"))?;
    let folder = FOLDER.iter().fold(state, |path, part| path.join(part));
    fs::create_dir_all(&folder)?;
    Ok(folder)
}

fn scene_beside(lock: &Path) -> PathBuf {
    lock.with_extension(Scene::EXTENSION)
}

#[derive(Debug)]
pub(crate) struct Recovery {
    lock: File,
    lock_path: PathBuf,
    scene: PathBuf,
}

impl Recovery {
    pub(crate) fn claim() -> io::Result<Self> {
        let folder = folder()?;
        let process = std::process::id();
        for _ in 0..CLAIMS {
            let window = WINDOWS.fetch_add(1, Ordering::Relaxed);
            let name = format!("{process}-{window}");
            let lock_path = folder.join(format!("{name}.{LOCK}"));
            let claiming = folder.join(format!("{name}.{CLAIMING}"));
            let lock = match OpenOptions::new()
                .read(true)
                .write(true)
                .create_new(true)
                .open(&claiming)
            {
                Ok(lock) => lock,
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            };
            let published = lock
                .try_lock()
                .map_err(io::Error::from)
                .and_then(|()| rikka_fs::rename_new(&claiming, &lock_path));
            match published {
                Ok(()) => {
                    return Ok(Self {
                        scene: scene_beside(&lock_path),
                        lock,
                        lock_path,
                    });
                }
                Err(error) => {
                    remove(&claiming);
                    if !matches!(
                        error.kind(),
                        io::ErrorKind::AlreadyExists
                            | io::ErrorKind::NotFound
                            | io::ErrorKind::WouldBlock
                    ) {
                        return Err(error);
                    }
                }
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "every recovery name is taken",
        ))
    }

    pub(crate) fn scene(&self) -> &Path {
        &self.scene
    }

    pub(crate) fn note_origin(&mut self, origin: Option<&Path>) -> io::Result<()> {
        self.lock.set_len(0)?;
        self.lock.rewind()?;
        if let Some(origin) = origin.and_then(Path::to_str) {
            self.lock.write_all(origin.as_bytes())?;
        }
        self.lock.flush()
    }

    pub(crate) fn discard(&self) {
        remove(&self.scene);
    }
}

impl Drop for Recovery {
    fn drop(&mut self) {
        if rikka_app::is_interrupted() && self.scene.exists() {
            return;
        }
        remove(&self.scene);
        remove(&self.lock_path);
    }
}

#[derive(Debug)]
pub(crate) struct Stale {
    _lock: File,
    lock_path: PathBuf,
    scene: PathBuf,
    origin: Option<PathBuf>,
    saved_at: SystemTime,
}

impl Stale {
    pub(crate) fn scene(&self) -> &Path {
        &self.scene
    }

    pub(crate) fn origin(&self) -> Option<&Path> {
        self.origin.as_deref()
    }

    pub(crate) fn discard(self) {
        remove(&self.scene);
        remove(&self.lock_path);
    }
}

pub(crate) fn find_stale() -> io::Result<Option<Stale>> {
    let mut newest: Option<Stale> = None;
    for entry in fs::read_dir(folder()?)? {
        let lock_path = entry?.path();
        let Some(extension) = lock_path.extension() else {
            continue;
        };
        if extension == CLAIMING {
            sweep_abandoned(&lock_path);
            continue;
        }
        if extension != LOCK {
            continue;
        }
        let Some(stale) = claim_stale(lock_path)? else {
            continue;
        };
        newest = match newest {
            Some(held) if held.saved_at >= stale.saved_at => Some(held),
            _ => Some(stale),
        };
    }
    Ok(newest)
}

fn claim_stale(lock_path: PathBuf) -> io::Result<Option<Stale>> {
    let mut lock = match OpenOptions::new().read(true).write(true).open(&lock_path) {
        Ok(lock) => lock,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let claimed =
        lock.try_lock().is_ok() && matches!(rikka_fs::is_same_file(&lock, &lock_path), Ok(true));
    if !claimed {
        return Ok(None);
    }
    let scene = scene_beside(&lock_path);
    let Ok(saved_at) = fs::metadata(&scene).and_then(|metadata| metadata.modified()) else {
        remove(&lock_path);
        return Ok(None);
    };
    let mut origin = String::new();
    let origin = match lock.read_to_string(&mut origin) {
        Ok(_) if !origin.is_empty() => Some(PathBuf::from(origin)),
        Ok(_) | Err(_) => None,
    };
    Ok(Some(Stale {
        _lock: lock,
        lock_path,
        scene,
        origin,
        saved_at,
    }))
}

fn sweep_abandoned(claiming: &Path) {
    let Ok(file) = OpenOptions::new().read(true).write(true).open(claiming) else {
        return;
    };
    if file.try_lock().is_ok() && matches!(rikka_fs::is_same_file(&file, claiming), Ok(true)) {
        remove(claiming);
    }
}

fn remove(path: &Path) {
    if let Err(error) = fs::remove_file(path)
        && error.kind() != io::ErrorKind::NotFound
    {
        tracing::warn!(path = %path.display(), %error, "failed to remove a recovery file");
    }
}
