use std::path::{Path, PathBuf};
use std::sync::Arc;

use launcher_install::{Progress, Stage, blocking};
use rikka_net::CancelToken;
use serde::{Deserialize, Serialize};

use crate::archive;
use crate::error::{Error, Result};
use crate::fs;
use crate::manifest::{Game, Manifest, Platform};
use crate::releases::Releases;
use crate::requirement::{Host, Requirement};
use crate::version::Version;

const RECORD: &str = "client.json";

const JAR: &str = "rikka-client.jar";

const NATIVES: &str = "natives";

const NATIVES_ARCHIVE: &str = "natives.zip";

const STAGING: &str = ".staging";

const REMOVED: &str = ".removed";

const REMEMBERED: &str = "release.json";

const ASSETS: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Build {
    Release(Version),
    Development,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Client {
    pub build: Build,
    pub game: Game,
    pub jar: PathBuf,
    pub library: PathBuf,
    pub requires: Vec<Requirement>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Record {
    game: Game,
    library: String,
    requires: Vec<Requirement>,
}

#[derive(Clone, Debug)]
pub struct Clients {
    root: PathBuf,
}

impl Client {
    pub fn open_development(folder: &Path) -> Result<Client> {
        Client::open(folder, Build::Development)
    }

    #[must_use]
    pub fn version(&self) -> Option<Version> {
        match self.build {
            Build::Release(version) => Some(version),
            Build::Development => None,
        }
    }

    fn open(folder: &Path, build: Build) -> Result<Client> {
        let path = folder.join(RECORD);
        let bytes = std::fs::read(&path).map_err(Error::io(&path))?;
        let record: Record = serde_json::from_slice(&bytes).map_err(|source| Error::Record {
            path: path.clone(),
            source,
        })?;
        if !crate::manifest::is_relative_path(&record.library) {
            return Err(Error::Record {
                path,
                source: serde::de::Error::custom(format!(
                    "the library {:?} lies outside the client",
                    record.library
                )),
            });
        }
        Ok(Client {
            build,
            game: record.game,
            jar: folder.join(JAR),
            library: folder.join(&record.library),
            requires: record.requires,
        })
    }
}

impl Clients {
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Clients {
        Clients { root: root.into() }
    }

    pub fn installed(&self) -> Result<Vec<Client>> {
        let mut clients = Vec::new();
        for version in self.versions()? {
            match Client::open(&self.folder(version), Build::Release(version)) {
                Ok(client) => clients.push(client),
                Err(error) => tracing::warn!("skipping Rikka Client {version}: {error}"),
            }
        }
        clients.sort_by_key(|client| std::cmp::Reverse(client.version()));
        Ok(clients)
    }

    fn versions(&self) -> Result<Vec<Version>> {
        let listing = match std::fs::read_dir(&self.root) {
            Ok(listing) => listing,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(Error::io(&self.root)(error)),
        };
        let mut versions = Vec::new();
        for entry in listing {
            let entry = entry.map_err(Error::io(&self.root))?;
            if let Some(version) = entry
                .file_name()
                .to_str()
                .and_then(|name| name.parse::<Version>().ok())
            {
                versions.push(version);
            }
        }
        Ok(versions)
    }

    pub fn newest_usable(&self, host: &Host) -> Result<Option<Client>> {
        Ok(self
            .installed()?
            .into_iter()
            .find(|client| host.meets(&client.requires)))
    }

    pub(crate) fn get(&self, version: Version) -> Result<Option<Client>> {
        let folder = self.folder(version);
        match folder.is_dir() {
            true => Client::open(&folder, Build::Release(version)).map(Some),
            false => Ok(None),
        }
    }

    pub(crate) async fn install(
        &self,
        releases: &Releases,
        manifest: &Manifest,
        platform: &Platform,
        cancel: CancelToken,
        report: impl Fn(Progress) + Send + Sync + 'static,
    ) -> Result<Client> {
        let version = manifest.version;
        let staging = self.root.join(STAGING).join(version.to_string());
        reset(&staging)?;
        let report: Arc<dyn Fn(Progress) + Send + Sync> = Arc::new(report);
        let total_bytes = manifest.client.size + platform.natives.size;
        let mut before = 0;
        let assets = [
            (&manifest.client, staging.join(JAR)),
            (&platform.natives, staging.join(NATIVES_ARCHIVE)),
        ];
        report(Progress {
            stage: Stage::Client,
            bytes: 0,
            total_bytes,
            files: 0,
            total_files: ASSETS,
        });
        for (files, (asset, destination)) in assets.iter().enumerate() {
            let shown = Arc::clone(&report);
            releases
                .download(
                    version,
                    asset,
                    destination,
                    cancel.clone(),
                    move |transferred| {
                        shown(Progress {
                            stage: Stage::Client,
                            bytes: (before + transferred).min(total_bytes),
                            total_bytes,
                            files,
                            total_files: ASSETS,
                        });
                    },
                )
                .await?;
            before += asset.size;
        }

        let archive = staging.join(NATIVES_ARCHIVE);
        let natives = staging.join(NATIVES);
        let (extracted, into) = (archive.clone(), natives.clone());
        blocking(move || archive::extract(&extracted, &into)).await?;
        std::fs::remove_file(&archive).map_err(Error::io(&archive))?;
        if !natives.join(&platform.library).is_file() {
            return Err(Error::NoLibrary {
                version,
                library: platform.library.clone(),
            });
        }
        let record = Record {
            game: manifest.game.clone(),
            library: format!("{NATIVES}/{}", platform.library),
            requires: platform.requires.clone(),
        };
        let record_path = staging.join(RECORD);
        let bytes = serde_json::to_vec_pretty(&record).map_err(|source| Error::Record {
            path: record_path.clone(),
            source,
        })?;
        rikka_fs::replace(&record_path, bytes).map_err(Error::io(&record_path))?;

        let folder = self.folder(version);
        match rikka_fs::rename_new(&staging, &folder) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                fs::remove(&staging)?;
            }
            Err(error) => return Err(Error::io(&folder)(error)),
        }
        report(Progress {
            stage: Stage::Client,
            bytes: total_bytes,
            total_bytes,
            files: ASSETS,
            total_files: ASSETS,
        });
        Client::open(&folder, Build::Release(version))
    }

    pub(crate) fn prune(&self, keep: &[Version]) -> Result<()> {
        let removed = self.root.join(REMOVED);
        fs::discard(&removed);
        for version in self.versions()? {
            if keep.contains(&version) {
                continue;
            }
            let folder = self.folder(version);
            let aside = removed.join(version.to_string());
            std::fs::create_dir_all(&removed).map_err(Error::io(&removed))?;
            if let Err(error) = std::fs::rename(&folder, &aside) {
                tracing::debug!("keeping {} while it is in use: {error}", folder.display());
            }
        }
        fs::discard(&removed);
        fs::discard(&self.root.join(STAGING));
        Ok(())
    }

    pub(crate) fn remember(&self, manifest: &[u8]) -> Result<()> {
        let path = self.root.join(REMEMBERED);
        rikka_fs::replace(&path, manifest).map_err(Error::io(&path))
    }

    #[must_use]
    pub fn remembered(&self) -> Option<Manifest> {
        let path = self.root.join(REMEMBERED);
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return None,
            Err(error) => {
                tracing::warn!("failed to read {}: {error}", path.display());
                return None;
            }
        };
        Manifest::from_json(&bytes)
            .inspect_err(|error| tracing::warn!("ignoring {}: {error}", path.display()))
            .ok()
    }

    fn folder(&self, version: Version) -> PathBuf {
        self.root.join(version.to_string())
    }
}

fn reset(folder: &Path) -> Result<()> {
    fs::remove(folder)?;
    std::fs::create_dir_all(folder).map_err(Error::io(folder))
}
