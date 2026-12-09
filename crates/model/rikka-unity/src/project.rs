use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rikka_model_core::path::has_extension;
use rikka_model_core::{ImportCtx, Limit, Result, Warning};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::asset::{Guid, Meta, UnityMaterial, meta_guid};
use crate::package::PREFAB_EXTENSIONS;
use crate::source::TEXT_LIMIT;

const ASSETS: &str = "Assets";
const META_SUFFIX: &str = ".meta";
const META_HEAD: u64 = 1024;
const DEPTH: usize = 32;

pub(crate) struct Project {
    root: PathBuf,
    paths: FxHashMap<Guid, String>,
    identical: Option<Guid>,
}

impl Project {
    pub(crate) fn root(model: &Path) -> Option<PathBuf> {
        if !meta_of(model).is_file() {
            return None;
        }
        model
            .ancestors()
            .find(|folder| folder.file_name() == Some(OsStr::new(ASSETS)))
            .and_then(Path::parent)
            .map(Path::to_owned)
    }

    pub(crate) fn index(root: &Path, model: &Path, ctx: &ImportCtx<'_>) -> Result<Self> {
        let mut paths = FxHashMap::default();
        let mut pending = vec![(root.join(ASSETS), ASSETS.to_owned(), 0)];
        while let Some((folder, unity, depth)) = pending.pop() {
            ctx.checkpoint()?;
            let Ok(entries) = fs::read_dir(&folder) else {
                continue;
            };
            for entry in entries.flatten() {
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                let name = entry.file_name();
                let Some(name) = name.to_str().filter(|name| !name.starts_with('.')) else {
                    continue;
                };
                let path = format!("{unity}/{name}");
                if kind.is_symlink() {
                    continue;
                }
                if kind.is_dir() {
                    if depth < DEPTH {
                        pending.push((entry.path(), path, depth + 1));
                    }
                    continue;
                }
                let Some(asset) = path.strip_suffix(META_SUFFIX) else {
                    continue;
                };
                if let Some(guid) = head(&entry.path()).as_deref().and_then(meta_guid) {
                    paths.insert(guid, asset.to_owned());
                }
            }
        }
        Ok(Self {
            root: root.to_owned(),
            paths,
            identical: head(&meta_of(model)).as_deref().and_then(meta_guid),
        })
    }

    pub(crate) fn identical(&self) -> Option<Guid> {
        self.identical
    }

    pub(crate) fn paths(&self) -> impl Iterator<Item = (Guid, &str)> {
        self.paths.iter().map(|(guid, path)| (*guid, path.as_str()))
    }

    pub(crate) fn meta(&self, guid: Guid) -> Option<Meta> {
        Meta::parse(&text(&meta_of(&self.file(guid)?))?)
    }

    pub(crate) fn material(&self, guid: Guid) -> Option<UnityMaterial> {
        UnityMaterial::parse(&text(&self.file(guid)?)?)
    }

    pub(crate) fn prefabs(&self, model: Guid) -> Vec<(Guid, &str, String)> {
        let Some(shared) = self.paths.get(&model).map(|path| family(path)) else {
            return Vec::new();
        };
        self.paths
            .iter()
            .filter(|(_, path)| has_extension(path, PREFAB_EXTENSIONS) && family(path) == shared)
            .filter_map(|(guid, path)| Some((*guid, path.as_str(), text(&self.root.join(path))?)))
            .collect()
    }

    pub(crate) fn contents(
        &self,
        wanted: &FxHashSet<Guid>,
        ctx: &mut ImportCtx<'_>,
    ) -> Result<FxHashMap<Guid, Arc<[u8]>>> {
        let allowed = ctx.options().limits.max_resource_bytes;
        let mut found = FxHashMap::default();
        for &guid in wanted {
            ctx.checkpoint()?;
            let Some(file) = self.file(guid) else {
                ctx.warn(Warning::MissingResource {
                    uri: self.root.display().to_string(),
                    reason: format!("no asset {guid} in the project"),
                });
                continue;
            };
            let read = fs::metadata(&file)
                .map_err(|error| error.to_string())
                .and_then(|metadata| {
                    Limit::ResourceBytes
                        .check(metadata.len(), allowed)
                        .map_err(|error| error.to_string())
                })
                .and_then(|()| fs::read(&file).map_err(|error| error.to_string()));
            match read {
                Ok(bytes) => {
                    ctx.charge(bytes.len() as u64)?;
                    found.insert(guid, bytes.into());
                }
                Err(reason) => ctx.warn(Warning::MissingResource {
                    uri: file.display().to_string(),
                    reason,
                }),
            }
        }
        Ok(found)
    }

    pub(crate) fn companions(&self, used: &[Guid]) -> Vec<PathBuf> {
        let model_meta = self
            .identical
            .and_then(|guid| self.file(guid))
            .map(|model| meta_of(&model));
        used.iter()
            .filter_map(|guid| self.file(*guid))
            .flat_map(|file| [meta_of(&file), file])
            .chain(model_meta)
            .collect()
    }

    fn file(&self, guid: Guid) -> Option<PathBuf> {
        Some(self.root.join(self.paths.get(&guid)?))
    }
}

fn family(path: &str) -> &str {
    let mut folders = path.match_indices('/').map(|(at, _)| at);
    match (folders.next(), folders.next()) {
        (Some(_), Some(end)) => &path[..end],
        _ => "",
    }
}

fn meta_of(path: &Path) -> PathBuf {
    let mut meta = path.as_os_str().to_owned();
    meta.push(META_SUFFIX);
    PathBuf::from(meta)
}

fn head(path: &Path) -> Option<String> {
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(META_HEAD)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn text(path: &Path) -> Option<String> {
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(TEXT_LIMIT)
        .read_to_end(&mut bytes)
        .ok()?;
    String::from_utf8(bytes).ok()
}
