use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::cache::{self, IconCache};
use crate::directory::Directory;
use crate::stamp::Stamp;
use crate::theme::Extension;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Entry {
    pub(crate) directory: u32,
    pub(crate) root: u32,
    pub(crate) extension: Extension,
}

#[derive(Debug)]
pub(crate) struct Index {
    roots: Vec<RootIndex>,
}

impl Index {
    pub(crate) fn build(
        directories: &[Directory],
        roots: &[PathBuf],
        previous: Option<&Index>,
    ) -> Index {
        Index {
            roots: roots
                .iter()
                .enumerate()
                .map(|(at, root)| {
                    let earlier = previous.and_then(|index| index.roots.get(at));
                    RootIndex::build(root, directories, earlier)
                })
                .collect(),
        }
    }

    pub(crate) fn entries(&self, name: &str) -> Vec<Entry> {
        let mut entries = Vec::new();
        for (root, index) in self.roots.iter().enumerate() {
            let root = root as u32;
            let mut found = |directory, extension| {
                entries.push(Entry {
                    directory,
                    root,
                    extension,
                });
            };
            match index {
                RootIndex::Cached(cached) => cached.cache.images(name, found),
                RootIndex::Scanned(scanned) => {
                    for &(directory, extension) in scanned.names.get(name).into_iter().flatten() {
                        found(directory, extension);
                    }
                }
            }
        }
        entries.sort_unstable();
        entries
    }
}

#[derive(Debug, Clone)]
enum RootIndex {
    Cached(Arc<Cached>),
    Scanned(Arc<Scanned>),
}

struct Cached {
    cache: IconCache,
    stamps: Stamps,
    file: Stamp,
}

#[derive(Debug)]
struct Scanned {
    folders: Vec<Option<Stamp>>,
    names: HashMap<Box<str>, Vec<(u32, Extension)>>,
}

#[derive(Debug, PartialEq, Eq)]
struct Stamps {
    root: Option<Stamp>,
    folders: Vec<Option<Stamp>>,
}

impl RootIndex {
    fn build(root: &Path, directories: &[Directory], previous: Option<&RootIndex>) -> RootIndex {
        let stamps = Stamps {
            root: Stamp::of(root),
            folders: directories
                .iter()
                .map(|directory| Stamp::of(&root.join(&directory.path)))
                .collect(),
        };
        let cache_path = root.join(cache::FILE_NAME);
        if let Some(file) = Stamp::of(&cache_path).filter(|file| stamps.precede(file)) {
            if let Some(RootIndex::Cached(cached)) = previous
                && cached.file == file
                && cached.stamps == stamps
            {
                return RootIndex::Cached(Arc::clone(cached));
            }
            if let Some(cache) = IconCache::open(&cache_path, directories) {
                return RootIndex::Cached(Arc::new(Cached {
                    cache,
                    stamps,
                    file,
                }));
            }
        }
        let previous = match previous {
            Some(RootIndex::Scanned(scanned)) => Some(scanned),
            _ => None,
        };
        if let Some(scanned) = previous.filter(|scanned| scanned.folders == stamps.folders) {
            return RootIndex::Scanned(Arc::clone(scanned));
        }
        RootIndex::Scanned(Arc::new(Scanned::read(
            root,
            directories,
            stamps.folders,
            previous.map(|scanned| &**scanned),
        )))
    }
}

impl Stamps {
    fn precede(&self, cache: &Stamp) -> bool {
        self.root
            .iter()
            .chain(self.folders.iter().flatten())
            .all(|stamp| cache.is_newer_or_same(stamp))
    }
}

impl Scanned {
    fn read(
        root: &Path,
        directories: &[Directory],
        folders: Vec<Option<Stamp>>,
        previous: Option<&Scanned>,
    ) -> Scanned {
        let unchanged = |at: usize| {
            previous.is_some_and(|previous| previous.folders.get(at) == Some(&folders[at]))
        };
        let mut names: HashMap<Box<str>, Vec<(u32, Extension)>> = match previous {
            Some(previous) => previous
                .names
                .iter()
                .filter_map(|(name, spots)| {
                    let kept: Vec<(u32, Extension)> = spots
                        .iter()
                        .copied()
                        .filter(|&(directory, _)| unchanged(directory as usize))
                        .collect();
                    (!kept.is_empty()).then(|| (name.clone(), kept))
                })
                .collect(),
            None => HashMap::new(),
        };
        for (at, directory) in directories.iter().enumerate() {
            if folders[at].is_none() || unchanged(at) {
                continue;
            }
            list(&root.join(&directory.path), at as u32, &mut names);
        }
        for spots in names.values_mut() {
            spots.sort_unstable();
            spots.shrink_to_fit();
        }
        names.shrink_to_fit();
        Scanned { folders, names }
    }
}

fn list(folder: &Path, directory: u32, names: &mut HashMap<Box<str>, Vec<(u32, Extension)>>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let file_name = entry.file_name();
        let Some((stem, extension)) = file_name.to_str().and_then(|name| name.rsplit_once('.'))
        else {
            continue;
        };
        let Some(extension) = Extension::from_name(extension) else {
            continue;
        };
        match names.get_mut(stem) {
            Some(spots) => spots.push((directory, extension)),
            None => {
                names.insert(Box::from(stem), vec![(directory, extension)]);
            }
        }
    }
}

impl std::fmt::Debug for Cached {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Cached")
            .field("file", &self.file)
            .finish_non_exhaustive()
    }
}
