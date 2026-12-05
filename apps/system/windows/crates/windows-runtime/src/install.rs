use std::fmt;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rikka_archive::ExtractOptions;
use rikka_net::{CancelToken, Checksum, ChecksumAlgorithm, Flow};
use rikka_sync::Mutex;
use rustix::fs::{CWD, RenameFlags, renameat_with};
use rustix::io::Errno;

use crate::error::{Defect, Error, Result};
use crate::runtime::{Channel, RuntimeId};
use crate::store::{InstalledRuntime, Runtimes};
use crate::version::RuntimeVersion;
use windows_files::Lock;
use windows_files::Staging;

const CHECKSUMS: &str = "SHA256SUMS";

const PREVIOUS: &str = "previous";

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum InstallProgress {
    Downloading(rikka_net::Progress),
    Extracting { done: u64, total: u64 },
}

type Report = Arc<Mutex<Box<dyn FnMut(InstallProgress) + Send>>>;

#[must_use]
pub struct Install<'a> {
    runtimes: &'a Runtimes,
    id: RuntimeId,
    channel: Channel,
    cancel: CancelToken,
    report: Report,
}

impl fmt::Debug for Install<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Install")
            .field("id", &self.id)
            .field("channel", &self.channel)
            .finish_non_exhaustive()
    }
}

impl<'a> Install<'a> {
    pub(crate) fn new(runtimes: &'a Runtimes, id: RuntimeId) -> Self {
        Install {
            runtimes,
            id,
            channel: Channel::default(),
            cancel: CancelToken::default(),
            report: Arc::new(Mutex::new(Box::new(|_| {}))),
        }
    }

    pub fn channel(mut self, channel: Channel) -> Self {
        self.channel = channel;
        self
    }

    pub fn cancel_token(mut self, token: CancelToken) -> Self {
        self.cancel = token;
        self
    }

    pub fn on_progress(mut self, progress: impl FnMut(InstallProgress) + Send + 'static) -> Self {
        self.report = Arc::new(Mutex::new(Box::new(progress)));
        self
    }

    pub fn run(self) -> Result<InstalledRuntime> {
        let root = self.runtimes.root();
        let name = self.id.name();
        fs::create_dir_all(root).map_err(Error::io(root))?;
        let _lock = Lock::keyed(root, name)?;
        let latest = self.latest()?;
        match self.runtimes.installed(self.id) {
            Ok(Some(installed)) if installed.version >= latest => return Ok(installed),
            Ok(_) => {}
            Err(error) => tracing::warn!("replacing broken {name} runtime: {error}"),
        }
        let checksum = self.checksum(&latest)?;
        let archive = self.download(&latest, checksum)?;
        let staging = Staging::claim(root, name)?;
        fs::create_dir(staging.path()).map_err(Error::io(staging.path()))?;
        self.extract(&archive, staging.path())?;
        let staged = single_folder(staging.path())?;
        let found = InstalledRuntime::load(self.id, &staged)?.version;
        if found != latest {
            return Err(Error::VersionMismatch {
                expected: latest,
                found,
            });
        }
        let destination = self.runtimes.path(self.id);
        swap(&staged, &destination, &staging.path().join(PREVIOUS))?;
        drop(staging);
        match fs::remove_file(&archive) {
            Err(error) if error.kind() != ErrorKind::NotFound => {
                tracing::warn!(path = %archive.display(), "failed to remove download: {error}");
            }
            _ => {}
        }
        InstalledRuntime::load(self.id, &destination)
    }

    fn latest(&self) -> Result<RuntimeVersion> {
        let url = self.runtimes.images(self.id, self.channel.pointer());
        self.runtimes.text(&url, &self.cancel)?.parse()
    }

    fn checksum(&self, version: &RuntimeVersion) -> Result<Checksum> {
        let archive = self.id.spec().archive;
        let url = self
            .runtimes
            .images(self.id, &format!("{version}/{CHECKSUMS}"));
        let listing = self.runtimes.text(&url, &self.cancel)?;
        let digest = windows_files::Checksums::new(&listing)
            .digest(archive)
            .ok_or_else(|| Error::MissingChecksum {
                url: url.clone(),
                archive: archive.to_owned(),
            })?;
        let invalid = || Error::InvalidChecksum {
            archive: archive.to_owned(),
            digest: digest.to_owned(),
        };
        let bytes = rikka_types::hex::decode(digest).map_err(|_| invalid())?;
        Checksum::new(ChecksumAlgorithm::Sha256, bytes).map_err(|_| invalid())
    }

    fn download(&self, version: &RuntimeVersion, checksum: Checksum) -> Result<PathBuf> {
        let spec = self.id.spec();
        let downloads = self.runtimes.downloads();
        fs::create_dir_all(downloads).map_err(Error::io(downloads))?;
        let destination = downloads.join(format!("{}-{version}-{}", spec.suite, spec.archive));
        let url = self
            .runtimes
            .images(self.id, &format!("{version}/{}", spec.archive));
        let report = Arc::clone(&self.report);
        self.runtimes
            .client()
            .download(&url, &destination)
            .resume(true)
            .checksum(checksum)
            .cancel_token(self.cancel.clone())
            .on_progress(move |progress| {
                (report.lock())(InstallProgress::Downloading(progress));
                Flow::Continue
            })
            .spawn()
            .join()
            .map_err(Error::fetch(&url))?;
        Ok(destination)
    }

    fn extract(&self, archive: &Path, staging: &Path) -> Result<()> {
        let report = Arc::clone(&self.report);
        let options = ExtractOptions::new()
            .cancel_token(self.cancel.clone())
            .on_progress(move |progress| {
                (report.lock())(InstallProgress::Extracting {
                    done: progress.total_bytes,
                    total: progress.total_size,
                });
                Flow::Continue
            });
        rikka_archive::extract_with(archive, staging, options).map_err(|source| match source {
            rikka_archive::Error::Cancelled => Error::Cancelled,
            source => Error::Extract {
                path: archive.to_owned(),
                source,
            },
        })?;
        Ok(())
    }
}

fn single_folder(staging: &Path) -> Result<PathBuf> {
    let entries = fs::read_dir(staging)
        .map_err(Error::io(staging))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(Error::io(staging))?;
    let [entry] = entries.as_slice() else {
        return Err(Error::not_runtime(staging, Defect::TopLevel(entries.len())));
    };
    if !entry
        .file_type()
        .map_err(Error::io(&entry.path()))?
        .is_dir()
    {
        return Err(Error::not_runtime(&entry.path(), Defect::NotFolder));
    }
    Ok(entry.path())
}

fn swap(staged: &Path, destination: &Path, previous: &Path) -> Result<()> {
    match renameat_with(CWD, staged, CWD, destination, RenameFlags::EXCHANGE) {
        Ok(()) => Ok(()),
        Err(Errno::NOENT) => {
            rikka_fs::rename_new(staged, destination).map_err(Error::io(destination))
        }
        Err(Errno::INVAL | Errno::NOSYS | Errno::NOTSUP) => {
            fs::rename(destination, previous).map_err(Error::io(destination))?;
            if let Err(error) = fs::rename(staged, destination) {
                restore(previous, destination);
                return Err(Error::io(destination)(error));
            }
            Ok(())
        }
        Err(errno) => Err(Error::io(destination)(io::Error::from(errno))),
    }
}

fn restore(previous: &Path, destination: &Path) {
    if let Err(error) = fs::rename(previous, destination) {
        tracing::warn!(path = %destination.display(), "failed to restore previous runtime: {error}");
    }
}
