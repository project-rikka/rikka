use std::ffi::OsString;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use rikka_net::{CancelToken, Client, Url};
use windows_vdf::{CommandLine, ToolManifest, Verb};

use crate::error::{Defect, Error, Result};
use crate::install::Install;
use crate::runtime::{Channel, RuntimeId};
use crate::version::RuntimeVersion;
use windows_files::Lock;
use windows_files::Staging;

const REPOSITORY: &str = "https://repo.steampowered.com";

const VERSIONS: &str = "VERSIONS.txt";

const DEPOT: &str = "depot";

const TOOL_MANIFEST: &str = "toolmanifest.vdf";

const TEXT_LIMIT: usize = 4 << 20;

#[derive(Debug, Clone)]
pub struct Runtimes {
    root: PathBuf,
    downloads: PathBuf,
    client: Client,
    repository: Url,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledRuntime {
    pub id: RuntimeId,
    pub path: PathBuf,
    pub version: RuntimeVersion,
    pub manifest: ToolManifest,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    Missing {
        latest: RuntimeVersion,
    },
    Current {
        installed: RuntimeVersion,
    },
    Outdated {
        installed: RuntimeVersion,
        latest: RuntimeVersion,
    },
}

impl Runtimes {
    pub fn open() -> Result<Runtimes> {
        let paths = rikka_dirs::Paths::resolve()?;
        Ok(Runtimes::new(
            paths.data_dir().join("windows").join("runtimes"),
            paths.cache_dir().join("windows").join("downloads"),
        ))
    }

    #[must_use]
    pub fn new(root: impl Into<PathBuf>, downloads: impl Into<PathBuf>) -> Runtimes {
        Runtimes {
            root: root.into(),
            downloads: downloads.into(),
            client: Client::new(),
            repository: Url::parse(REPOSITORY).expect("the runtime repository address is valid"),
        }
    }

    #[must_use]
    pub fn with_repository(mut self, repository: Url) -> Runtimes {
        self.repository = repository;
        self
    }

    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    #[must_use]
    pub fn path(&self, id: RuntimeId) -> PathBuf {
        self.root.join(id.name())
    }

    pub fn installed(&self, id: RuntimeId) -> Result<Option<InstalledRuntime>> {
        let path = self.path(id);
        if !path.is_dir() {
            return Ok(None);
        }
        InstalledRuntime::load(id, &path).map(Some)
    }

    pub fn latest(&self, id: RuntimeId, channel: Channel) -> Result<RuntimeVersion> {
        let url = self.images(id, channel.pointer());
        self.text(&url, &CancelToken::default())?.parse()
    }

    pub fn status(&self, id: RuntimeId, channel: Channel) -> Result<Status> {
        let latest = self.latest(id, channel)?;
        Ok(match self.installed(id)? {
            None => Status::Missing { latest },
            Some(installed) if installed.version >= latest => Status::Current {
                installed: installed.version,
            },
            Some(installed) => Status::Outdated {
                installed: installed.version,
                latest,
            },
        })
    }

    pub fn install(&self, id: RuntimeId) -> Install<'_> {
        Install::new(self, id)
    }

    pub fn remove(&self, id: RuntimeId) -> Result<()> {
        let path = self.path(id);
        let _lock = Lock::keyed(&self.root, id.name())?;
        let staging = Staging::claim(&self.root, id.name())?;
        match fs::rename(&path, staging.path()) {
            Err(error) if error.kind() == ErrorKind::NotFound => Err(Error::NotInstalled(id)),
            Err(error) => Err(Error::io(&path)(error)),
            Ok(()) => Ok(()),
        }
    }

    pub(crate) fn downloads(&self) -> &Path {
        &self.downloads
    }

    pub(crate) fn client(&self) -> &Client {
        &self.client
    }

    pub(crate) fn images(&self, id: RuntimeId, file: &str) -> String {
        format!(
            "{}/{}/images/{file}",
            self.repository.as_str().trim_end_matches('/'),
            id.spec().suite
        )
    }

    pub(crate) fn text(&self, url: &str, cancel: &CancelToken) -> Result<String> {
        let bytes = self
            .client
            .blocking()
            .get(url)
            .cancel_token(cancel.clone())
            .send()
            .and_then(rikka_net::blocking::Response::error_for_status)
            .and_then(|response| response.bytes_limited(TEXT_LIMIT))
            .map_err(Error::fetch(url))?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }
}

impl InstalledRuntime {
    pub(crate) fn load(id: RuntimeId, path: &Path) -> Result<InstalledRuntime> {
        let versions_path = path.join(VERSIONS);
        let versions = read(&versions_path, Defect::MissingVersions, path)?;
        let version = depot_version(&versions)
            .ok_or_else(|| Error::not_runtime(path, Defect::MissingDepotVersion))?
            .parse()?;
        let manifest_path = path.join(TOOL_MANIFEST);
        let manifest: ToolManifest = read(&manifest_path, Defect::MissingManifest, path)?
            .parse()
            .map_err(|source| Error::Manifest {
                path: manifest_path.clone(),
                source,
            })?;
        if !path.join(manifest.commandline.program()).is_file() {
            return Err(Error::not_runtime(path, Defect::MissingEntryPoint));
        }
        Ok(InstalledRuntime {
            id,
            path: path.to_owned(),
            version,
            manifest,
        })
    }

    #[must_use]
    pub fn entry_point(&self) -> &CommandLine {
        &self.manifest.commandline
    }

    #[must_use]
    pub fn command(&self, verb: Verb) -> Vec<OsString> {
        self.manifest.commandline.argv(&self.path, verb)
    }
}

impl RuntimeId {
    pub fn required_by(manifest: &ToolManifest) -> Result<Option<RuntimeId>> {
        manifest
            .require_tool_appid
            .map(|app_id| RuntimeId::from_app_id(app_id).ok_or(Error::UnknownAppId(app_id)))
            .transpose()
    }
}

fn read(path: &Path, missing: Defect, runtime: &Path) -> Result<String> {
    match fs::read_to_string(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => {
            Err(Error::not_runtime(runtime, missing))
        }
        Err(error) => Err(Error::io(path)(error)),
        Ok(text) => Ok(text),
    }
}

fn depot_version(versions: &str) -> Option<&str> {
    versions
        .lines()
        .filter(|line| !line.starts_with('#'))
        .find_map(|line| {
            let mut fields = line.split('\t');
            (fields.next()?.trim() == DEPOT).then(|| fields.next().map(str::trim))?
        })
        .filter(|version| !version.is_empty())
}
