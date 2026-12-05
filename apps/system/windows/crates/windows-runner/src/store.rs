use std::fs;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};

use windows_vdf::ToolManifest;

use crate::catalog::Catalog;
use crate::copy::copy_tree;
use crate::error::{Error, Result};
use crate::family::{Family, Source};
use crate::install::Install;
use crate::release::{ARCH_SUFFIX, Release};
use crate::tool::{self, PROTON};
use crate::version::Version;
use windows_files::Lock;
use windows_files::Staging;

#[derive(Debug, Clone)]
pub struct Runners {
    root: PathBuf,
    downloads: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Runner {
    pub name: String,
    pub path: PathBuf,
    pub display_name: String,
    pub manifest: ToolManifest,
    pub identity: Option<Identity>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub family: Family,
    pub version: Version,
}

#[derive(Debug, Default)]
pub struct Listing {
    pub runners: Vec<Runner>,
    pub rejected: Vec<Rejected>,
}

#[derive(Debug)]
pub struct Rejected {
    pub path: PathBuf,
    pub error: Error,
}

impl Runners {
    pub fn open() -> Result<Runners> {
        let paths = rikka_dirs::Paths::resolve()?;
        Ok(Runners::new(
            paths.data_dir().join("windows").join("runners"),
            paths.cache_dir().join("windows").join("downloads"),
        ))
    }

    #[must_use]
    pub fn new(root: impl Into<PathBuf>, downloads: impl Into<PathBuf>) -> Runners {
        Runners {
            root: root.into(),
            downloads: downloads.into(),
        }
    }

    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    pub(crate) fn downloads(&self) -> &Path {
        &self.downloads
    }

    pub fn list(&self) -> Result<Listing> {
        let entries = match fs::read_dir(&self.root) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Listing::default()),
            Err(error) => return Err(Error::io(&self.root)(error)),
            Ok(entries) => entries,
        };
        let mut listing = Listing::default();
        for entry in entries {
            let entry = entry.map_err(Error::io(&self.root))?;
            let path = entry.path();
            let hidden = entry.file_name().to_string_lossy().starts_with('.');
            let folder = entry.file_type().map_err(Error::io(&path))?.is_dir();
            if hidden || !folder {
                continue;
            }
            match Runner::load(&path) {
                Ok(runner) => listing.runners.push(runner),
                Err(error) => listing.rejected.push(Rejected { path, error }),
            }
        }
        listing
            .runners
            .sort_by(|left, right| left.name.cmp(&right.name));
        Ok(listing)
    }

    pub fn get(&self, name: &str) -> Result<Runner> {
        let path = self.path_of(name)?;
        if !path.is_dir() {
            return Err(Error::NotInstalled(name.to_owned()));
        }
        Runner::load(&path)
    }

    pub fn remove(&self, name: &str) -> Result<()> {
        let path = self.path_of(name)?;
        let _lock = Lock::keyed(&self.root, name)?;
        let staging = Staging::claim(&self.root, name)?;
        match fs::rename(&path, staging.path()) {
            Err(error) if error.kind() == ErrorKind::NotFound => {
                Err(Error::NotInstalled(name.to_owned()))
            }
            Err(error) => Err(Error::io(&path)(error)),
            Ok(()) => Ok(()),
        }
    }

    pub fn import(&self, source: &Path) -> Result<Runner> {
        let name = source
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| Error::InvalidName(source.display().to_string()))?;
        let destination = self.path_of(name)?;
        tool::inspect(source)?;
        let _lock = Lock::keyed(&self.root, name)?;
        if destination.exists() {
            return Err(Error::AlreadyInstalled(name.to_owned()));
        }
        let staging = Staging::claim(&self.root, name)?;
        copy_tree(source, staging.path())?;
        self.place(staging.path(), &destination)
    }

    pub fn install<'a>(&'a self, catalog: &'a Catalog, release: &'a Release) -> Install<'a> {
        Install::new(self, catalog, release)
    }

    pub(crate) fn path_of(&self, name: &str) -> Result<PathBuf> {
        let mut components = Path::new(name).components();
        let single =
            matches!(components.next(), Some(Component::Normal(_))) && components.next().is_none();
        if !single || name.starts_with('.') {
            return Err(Error::InvalidName(name.to_owned()));
        }
        Ok(self.root.join(name))
    }

    pub(crate) fn place(&self, staged: &Path, destination: &Path) -> Result<Runner> {
        tool::inspect(staged)?;
        match rikka_fs::rename_new(staged, destination) {
            Err(error) if error.kind() == ErrorKind::AlreadyExists => Err(Error::AlreadyInstalled(
                destination
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            )),
            Err(error) => Err(Error::io(destination)(error)),
            Ok(()) => Runner::load(destination),
        }
    }
}

impl Runner {
    fn load(path: &Path) -> Result<Runner> {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| Error::InvalidName(path.display().to_string()))?
            .to_owned();
        let tool = tool::inspect(path)?;
        let identity = std::iter::once(name.as_str())
            .chain(tool.compatibility.iter().flat_map(|tool| {
                std::iter::once(tool.name.as_str()).chain(tool.display_name.as_deref())
            }))
            .find_map(Identity::from_name);
        let display_name = tool
            .compatibility
            .iter()
            .find_map(|tool| tool.display_name.clone())
            .unwrap_or_else(|| name.clone());
        Ok(Runner {
            path: path.to_owned(),
            name,
            display_name,
            manifest: tool.manifest,
            identity,
        })
    }

    #[must_use]
    pub fn proton(&self) -> PathBuf {
        self.path.join(PROTON)
    }

    #[must_use]
    pub fn required_app_id(&self) -> Option<u32> {
        self.manifest.require_tool_appid
    }
}

impl Identity {
    fn from_name(name: &str) -> Option<Identity> {
        Family::sources()
            .iter()
            .find_map(|source| Identity::from_source(source, name))
    }

    fn from_source(source: &Source, name: &str) -> Option<Identity> {
        let rest = name.strip_prefix(source.tool_prefix)?;
        let rest = rest.split_whitespace().next()?;
        let version = rest.strip_suffix(ARCH_SUFFIX).unwrap_or(rest);
        (!version.is_empty()).then(|| Identity {
            family: source.family,
            version: Version::new(version),
        })
    }
}
