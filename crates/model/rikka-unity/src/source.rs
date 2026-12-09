use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rikka_model_core::{ImportCtx, Result};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::asset::{Guid, Meta, UnityMaterial};
use crate::package::Package;
use crate::project::Project;

pub(crate) const TEXT_LIMIT: u64 = 4 << 20;

const PACKAGE_EXTENSION: &str = "unitypackage";

pub(crate) enum Place {
    Project(PathBuf),
    Package(PathBuf),
}

impl Place {
    pub(crate) fn around(model: &Path) -> Vec<Self> {
        let mut places: Vec<Self> = Project::root(model)
            .map(Self::Project)
            .into_iter()
            .collect();
        let folder = model.parent();
        for folder in [folder, folder.and_then(Path::parent)]
            .into_iter()
            .flatten()
        {
            let Ok(entries) = fs::read_dir(folder) else {
                continue;
            };
            let mut packages: Vec<PathBuf> = entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| {
                    path.extension()
                        .and_then(|extension| extension.to_str())
                        .is_some_and(|extension| extension.eq_ignore_ascii_case(PACKAGE_EXTENSION))
                        && path.is_file()
                })
                .collect();
            packages.sort();
            places.extend(packages.into_iter().map(Self::Package));
        }
        places
    }

    pub(crate) fn open(&self, model: &Path, bytes: &[u8], ctx: &ImportCtx<'_>) -> Result<Source> {
        Ok(match self {
            Self::Project(root) => Source::Project(Project::index(root, model, ctx)?),
            Self::Package(file) => {
                let mut package = Package::open(file, &|| ctx.checkpoint())?;
                package.identify_bytes(bytes);
                Source::Package(package)
            }
        })
    }

    pub(crate) fn path(&self) -> &Path {
        match self {
            Self::Project(root) | Self::Package(root) => root,
        }
    }
}

pub(crate) enum Source {
    Project(Project),
    Package(Package),
}

impl Source {
    pub(crate) fn identical(&self) -> Option<Guid> {
        match self {
            Self::Project(project) => project.identical(),
            Self::Package(package) => package.identical(),
        }
    }

    pub(crate) fn paths(&self) -> Vec<(Guid, &str)> {
        let mut paths: Vec<(Guid, &str)> = match self {
            Self::Project(project) => project.paths().collect(),
            Self::Package(package) => package.paths().collect(),
        };
        paths.sort_unstable_by(|left, right| left.1.cmp(right.1).then(left.0.cmp(&right.0)));
        paths
    }

    pub(crate) fn meta(&self, guid: Guid) -> Option<Meta> {
        match self {
            Self::Project(project) => project.meta(guid),
            Self::Package(package) => package.meta(guid),
        }
    }

    pub(crate) fn material(&self, guid: Guid) -> Option<UnityMaterial> {
        match self {
            Self::Project(project) => project.material(guid),
            Self::Package(package) => package.material(guid),
        }
    }

    pub(crate) fn prefabs(&self, model: Option<Guid>) -> Vec<(Guid, String, String)> {
        let mut prefabs: Vec<(Guid, String, String)> = match self {
            Self::Project(project) => model
                .map(|model| project.prefabs(model))
                .unwrap_or_default()
                .into_iter()
                .map(|(guid, path, text)| (guid, path.to_owned(), text))
                .collect(),
            Self::Package(package) => package
                .prefabs()
                .map(|(guid, path, text)| (guid, path.to_owned(), text.to_owned()))
                .collect(),
        };
        prefabs.sort_unstable_by(|left, right| left.1.cmp(&right.1).then(left.0.cmp(&right.0)));
        prefabs
    }

    pub(crate) fn companions(&self, used: &[Guid]) -> Vec<PathBuf> {
        match self {
            Self::Project(project) => project.companions(used),
            Self::Package(package) => vec![package.file().to_path_buf()],
        }
    }

    pub(crate) fn contents(
        &self,
        wanted: &FxHashSet<Guid>,
        ctx: &mut ImportCtx<'_>,
    ) -> Result<FxHashMap<Guid, Arc<[u8]>>> {
        match self {
            Self::Project(project) => project.contents(wanted, ctx),
            Self::Package(package) => package.contents(wanted, ctx),
        }
    }
}
