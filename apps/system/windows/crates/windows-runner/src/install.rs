use std::fmt;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rikka_archive::ExtractOptions;
use rikka_net::{CancelToken, Checksum, Flow};
use rikka_sync::Mutex;

use crate::catalog::Catalog;
use crate::error::{Error, Result};
use crate::release::{Release, Verification};
use crate::store::{Runner, Runners};
use crate::tool;
use windows_files::Lock;
use windows_files::Staging;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum InstallProgress {
    Downloading(rikka_net::Progress),
    Extracting { done: u64, total: u64 },
}

type Report = Arc<Mutex<Box<dyn FnMut(InstallProgress) + Send>>>;

#[must_use]
pub struct Install<'a> {
    runners: &'a Runners,
    catalog: &'a Catalog,
    release: &'a Release,
    unverified: bool,
    cancel: CancelToken,
    report: Report,
}

impl fmt::Debug for Install<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Install")
            .field("release", &self.release.tag)
            .field("unverified", &self.unverified)
            .finish_non_exhaustive()
    }
}

impl<'a> Install<'a> {
    pub(crate) fn new(runners: &'a Runners, catalog: &'a Catalog, release: &'a Release) -> Self {
        Install {
            runners,
            catalog,
            release,
            unverified: false,
            cancel: CancelToken::default(),
            report: Arc::new(Mutex::new(Box::new(|_| {}))),
        }
    }

    pub fn accept_unverified(mut self) -> Self {
        self.unverified = true;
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

    pub fn run(self) -> Result<Runner> {
        let root = self.runners.root();
        let key = self.release.asset.stem();
        let destination = self.runners.path_of(key)?;
        let _lock = Lock::keyed(root, key)?;
        if destination.exists() {
            return Err(Error::AlreadyInstalled(key.to_owned()));
        }
        let checksum = self.checksum()?;
        let archive = self.download(checksum)?;
        let staging = Staging::claim(root, key)?;
        fs::create_dir(staging.path()).map_err(Error::io(staging.path()))?;
        self.extract(&archive, staging.path())?;
        let staged = tool::single_folder(staging.path())?;
        let name = staged
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| Error::InvalidName(staged.display().to_string()))?;
        let runner = self.runners.place(&staged, &self.runners.path_of(name)?)?;
        match fs::remove_file(&archive) {
            Err(error) if error.kind() != ErrorKind::NotFound => {
                tracing::warn!(path = %archive.display(), "failed to remove download: {error}");
            }
            _ => {}
        }
        Ok(runner)
    }

    fn checksum(&self) -> Result<Option<Checksum>> {
        let asset = &self.release.asset;
        match &self.release.verification {
            Verification::ChecksumFile { url, algorithm } => {
                let listing = self.catalog.checksum_listing(url, &self.cancel)?;
                let digest = windows_files::Checksums::new(&listing)
                    .digest(&asset.name)
                    .ok_or_else(|| Error::MissingChecksum {
                        url: url.to_string(),
                        asset: asset.name.clone(),
                    })?;
                let invalid = || Error::InvalidChecksum {
                    asset: asset.name.clone(),
                    digest: digest.to_owned(),
                };
                let bytes = rikka_types::hex::decode(digest).map_err(|_| invalid())?;
                Checksum::new(*algorithm, bytes)
                    .map(Some)
                    .map_err(|_| invalid())
            }
            Verification::Digest(checksum) => Ok(Some(checksum.clone())),
            Verification::Unverified if self.unverified => Ok(None),
            Verification::Unverified => Err(Error::Unverified {
                tag: self.release.tag.clone(),
            }),
        }
    }

    fn download(&self, checksum: Option<Checksum>) -> Result<PathBuf> {
        let downloads = self.runners.downloads();
        fs::create_dir_all(downloads).map_err(Error::io(downloads))?;
        let destination = downloads.join(&self.release.asset.name);
        let url = self.release.asset.url.as_str();
        let report = Arc::clone(&self.report);
        let mut download = self
            .catalog
            .client()
            .download(url, &destination)
            .resume(true)
            .cancel_token(self.cancel.clone())
            .on_progress(move |progress| {
                (report.lock())(InstallProgress::Downloading(progress));
                Flow::Continue
            });
        if let Some(checksum) = checksum {
            download = download.checksum(checksum);
        }
        download.spawn().join().map_err(Error::fetch(url))?;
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
