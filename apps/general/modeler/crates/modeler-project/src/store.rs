use std::collections::BTreeSet;
use std::fs::{self, File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};

use rikka_fs::Replace;
use rikka_rk3d::{Digest, Document};

use crate::error::{Error, Result};
use crate::journal::{FORMAT, Journal};

const JOURNAL: &str = "journal.json";
const PIECES: &str = "pieces";
const LOCK: &str = "lock";

/// A folder of pieces named by their hashes, and the journal that says what they make. It is
/// locked against every other program for as long as this lives.
#[derive(Debug)]
pub(crate) struct Store {
    folder: PathBuf,
    _lock: File,
}

fn failed(path: &Path) -> impl FnOnce(io::Error) -> Error + use<> {
    let path = path.to_path_buf();
    move |source| Error::Store { path, source }
}

impl Store {
    pub(crate) fn open(folder: PathBuf) -> Result<Store> {
        fs::create_dir_all(&folder).map_err(failed(&folder))?;
        let path = folder.join(LOCK);
        let lock = File::options()
            .create(true)
            .write(true)
            .truncate(false)
            .open(&path)
            .map_err(failed(&path))?;
        match lock.try_lock() {
            Ok(()) => Ok(Store {
                folder,
                _lock: lock,
            }),
            Err(TryLockError::WouldBlock) => Err(Error::InUse),
            Err(TryLockError::Error(source)) => Err(failed(&path)(source)),
        }
    }

    /// The folder that holds the stores of all models.
    pub(crate) fn shelf(&self) -> &Path {
        self.folder.parent().unwrap_or(&self.folder)
    }

    fn piece(&self, digest: &Digest) -> PathBuf {
        let name = digest.to_string();
        self.folder.join(PIECES).join(&name[..2]).join(&name[2..])
    }

    pub(crate) fn journal(&self) -> Result<Option<Journal>> {
        let path = self.folder.join(JOURNAL);
        match path.is_file() {
            true => FORMAT
                .load(&path)
                .map(Some)
                .map_err(|error| Error::Damaged(error.to_string())),
            false => Ok(None),
        }
    }

    pub(crate) fn write(&self, journal: &Journal) -> Result<()> {
        let path = self.folder.join(JOURNAL);
        let json = FORMAT
            .encode(journal)
            .map_err(|error| Error::Damaged(error.to_string()))?;
        Replace::new(&path)
            .private()
            .write(json)
            .map_err(failed(&path))
    }

    pub(crate) fn put(&self, digest: &Digest, bytes: &[u8]) -> Result<()> {
        let path = self.piece(digest);
        let known = fs::metadata(&path).map(|known| known.len());
        if known.is_ok_and(|length| length == bytes.len() as u64) {
            return Ok(());
        }
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).map_err(failed(folder))?;
        }
        Replace::new(&path)
            .private()
            .unsynced()
            .write(bytes)
            .map_err(failed(&path))
    }

    pub(crate) fn get(&self, digest: &Digest) -> Result<Vec<u8>> {
        let path = self.piece(digest);
        let bytes = fs::read(&path).map_err(failed(&path))?;
        match Digest::from_bytes(&bytes) == *digest {
            true => Ok(bytes),
            false => Err(Error::Damaged(format!("{} was altered", path.display()))),
        }
    }

    /// Deletes every piece no version of the journal needs.
    pub(crate) fn sweep(&self, journal: &Journal) -> Result<()> {
        let mut kept = BTreeSet::new();
        for version in journal.versions.values() {
            if kept.insert(version.fingerprint) {
                let model = self.get(&version.fingerprint)?;
                kept.extend(Document::listed_pieces(&model)?.into_values());
            }
            kept.extend(version.references.values().map(|hung| hung.picture));
        }
        let kept: BTreeSet<String> = kept.iter().map(ToString::to_string).collect();
        self.keep_only(&kept).map_err(failed(&self.folder))
    }

    fn keep_only(&self, kept: &BTreeSet<String>) -> io::Result<()> {
        for folder in fs::read_dir(self.folder.join(PIECES))? {
            let folder = folder?;
            let start = folder.file_name().to_string_lossy().into_owned();
            for piece in fs::read_dir(folder.path())? {
                let piece = piece?;
                let name = format!("{start}{}", piece.file_name().to_string_lossy());
                if !kept.contains(&name) {
                    fs::remove_file(piece.path())?;
                }
            }
        }
        Ok(())
    }
}
