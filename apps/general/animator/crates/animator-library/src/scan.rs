use std::collections::{HashMap, HashSet};
use std::fs::Metadata;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rikka_model::rk3d::BODY;
use rikka_model::{Member, Members, ModelFile, registry};
use rikka_types::CancelToken;

use crate::entry::Stamp;
use crate::format::Format;
use crate::location::{Layout, Location};
use crate::shelf::Shelf;

const DEEPEST: usize = 8;
const MOST_FILES: usize = 100_000;
const PICTURES: [&str; 4] = ["png", "jpg", "jpeg", "webp"];
const FOLDER_PICTURES: [&str; 2] = ["preview.png", "thumbnail.png"];

pub(crate) struct Found {
    pub(crate) path: PathBuf,
    pub(crate) member: Option<Arc<str>>,
    pub(crate) name: Arc<str>,
    pub(crate) shelf: Shelf,
    pub(crate) folder: Arc<str>,
    pub(crate) format: Format,
    pub(crate) stamp: Stamp,
    pub(crate) sidecar: Option<PathBuf>,
}

pub(crate) struct Packages {
    listed: HashMap<PathBuf, Listed>,
    cancel: CancelToken,
}

struct Listed {
    stamp: Stamp,
    members: Arc<[Listing]>,
}

struct Listing {
    member: Arc<str>,
    name: Arc<str>,
}

fn listings(path: &Path, members: &Members) -> Arc<[Listing]> {
    let listed = |member: &Member, name: String| Listing {
        member: Arc::from(member.name.as_str()),
        name: Arc::from(name),
    };
    if Format::from_path(path) != Some(Format::Rk3d) {
        return members
            .entries()
            .iter()
            .map(|member| {
                let name = ModelFile::new(path).with_member(&member.name).stem();
                listed(member, name)
            })
            .collect();
    }
    let stem = ModelFile::new(path).stem();
    let outfits: Vec<&Member> = members
        .entries()
        .iter()
        .filter(|member| member.name != BODY)
        .collect();
    match outfits[..] {
        [] => members
            .entries()
            .iter()
            .map(|body| listed(body, stem.clone()))
            .collect(),
        [outfit] => Arc::from([listed(outfit, stem)]),
        _ => outfits
            .iter()
            .map(|outfit| listed(outfit, format!("{stem} \u{2013} {}", outfit.label)))
            .collect(),
    }
}

impl Packages {
    pub(crate) fn new(cancel: CancelToken) -> Self {
        Self {
            listed: HashMap::new(),
            cancel,
        }
    }

    pub(crate) fn retain(&mut self, keep: impl Fn(&Path) -> bool) {
        self.listed.retain(|path, _| keep(path));
    }

    fn members(&mut self, path: &Path, stamp: Stamp) -> Arc<[Listing]> {
        if let Some(listed) = self.listed.get(path)
            && listed.stamp == stamp
        {
            return Arc::clone(&listed.members);
        }
        let listed = registry()
            .container_for(path)
            .map(|container| container.members(path, &self.cancel));
        let members: Arc<[Listing]> = match listed {
            Some(Ok(members)) => listings(path, &members),
            Some(Err(error)) => {
                tracing::debug!(path = %path.display(), %error, "failed to list package models");
                Arc::from([])
            }
            None => Arc::from([]),
        };
        self.listed.insert(
            path.to_path_buf(),
            Listed {
                stamp,
                members: Arc::clone(&members),
            },
        );
        members
    }
}

pub(crate) fn scan(location: &Location, packages: &mut Packages) -> io::Result<Vec<Found>> {
    let mut walk = Walk {
        found: Vec::new(),
        visited: HashSet::new(),
        folders: HashMap::new(),
        files: 0,
        packages,
    };
    match location.layout {
        Layout::Shelf(shelf) => walk.folder(&location.root, shelf, "", 0)?,
        Layout::Library => {
            for (path, metadata) in listing(&location.root)? {
                let shelf = path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .and_then(Shelf::from_folder);
                if let (true, Some(shelf)) = (metadata.is_dir(), shelf) {
                    walk.folder(&path, shelf, "", 0)?;
                }
            }
        }
    }
    Ok(walk.found)
}

struct Walk<'a> {
    found: Vec<Found>,
    visited: HashSet<PathBuf>,
    folders: HashMap<String, Arc<str>>,
    files: usize,
    packages: &'a mut Packages,
}

impl Walk<'_> {
    fn folder(&mut self, dir: &Path, shelf: Shelf, relative: &str, depth: usize) -> io::Result<()> {
        let canonical = std::fs::canonicalize(dir)?;
        if !self.visited.insert(canonical) {
            return Ok(());
        }
        let children = listing(dir)?;
        let names: HashMap<String, &Path> = children
            .iter()
            .filter(|(_, metadata)| metadata.is_file())
            .filter_map(|(path, _)| {
                let name = path.file_name()?.to_str()?.to_lowercase();
                Some((name, path.as_path()))
            })
            .collect();
        let files: Vec<(&PathBuf, &Metadata, Format)> = children
            .iter()
            .filter(|(_, metadata)| metadata.is_file())
            .filter_map(|(path, metadata)| {
                let format = Format::from_path(path)
                    .filter(|format| format.is_listed() && *format != Format::Rk3d)?;
                Some((path, metadata, format))
            })
            .collect();
        let models = files
            .iter()
            .filter(|(_, _, format)| format.is_model())
            .count();
        let folder = self.intern(relative);
        let packages: Vec<(&PathBuf, &Metadata)> = match shelf.holds_models() {
            true => children
                .iter()
                .filter(|(path, metadata)| {
                    metadata.is_file() && registry().container_for(path).is_some()
                })
                .map(|(path, metadata)| (path, metadata))
                .collect(),
            false => Vec::new(),
        };
        for (path, metadata) in packages {
            let stamp = Stamp {
                size: metadata.len(),
                modified: metadata.modified()?,
            };
            for listing in self.packages.members(path, stamp).iter() {
                let member = &listing.member;
                let Some(format) =
                    Format::of_model(&ModelFile::new(path).with_member(member.as_ref()))
                else {
                    continue;
                };
                if !format.is_model() || !self.count(dir) {
                    continue;
                }
                self.found.push(Found {
                    path: path.clone(),
                    member: Some(Arc::clone(member)),
                    name: Arc::clone(&listing.name),
                    shelf,
                    folder: Arc::clone(&folder),
                    format,
                    stamp,
                    sidecar: None,
                });
            }
        }
        for (path, metadata, format) in files {
            if !self.count(dir) {
                return Ok(());
            }
            let lone_model = shelf.holds_models() && format.is_model() && models == 1;
            let sidecar = sidecar(path, &names).or_else(|| match lone_model {
                true => folder_picture(&names),
                false => None,
            });
            self.found.push(Found {
                path: path.clone(),
                member: None,
                name: Arc::from(ModelFile::new(path).stem()),
                shelf,
                folder: Arc::clone(&folder),
                format,
                stamp: Stamp {
                    size: metadata.len(),
                    modified: metadata.modified()?,
                },
                sidecar,
            });
        }
        if depth >= DEEPEST {
            return Ok(());
        }
        for (path, metadata) in &children {
            if !metadata.is_dir() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            let nested = match relative.is_empty() {
                true => name.to_owned(),
                false => format!("{relative}/{name}"),
            };
            if let Err(error) = self.folder(path, shelf, &nested, depth + 1) {
                tracing::debug!(path = %path.display(), %error, "failed to scan library folder");
            }
        }
        Ok(())
    }

    fn count(&mut self, dir: &Path) -> bool {
        self.files += 1;
        if self.files == MOST_FILES + 1 {
            tracing::warn!(path = %dir.display(), "library holds too many files, rest skipped");
        }
        self.files <= MOST_FILES
    }

    fn intern(&mut self, relative: &str) -> Arc<str> {
        Arc::clone(
            self.folders
                .entry(relative.to_owned())
                .or_insert_with(|| Arc::from(relative)),
        )
    }
}

fn listing(dir: &Path) -> io::Result<Vec<(PathBuf, Metadata)>> {
    let mut children = Vec::new();
    for child in std::fs::read_dir(dir)? {
        let child = child?;
        let hidden = child
            .file_name()
            .to_str()
            .is_none_or(|name| name.starts_with('.'));
        if hidden {
            continue;
        }
        let path = child.path();
        let metadata = match child.file_type()?.is_symlink() {
            true => std::fs::metadata(&path),
            false => child.metadata(),
        };
        match metadata {
            Ok(metadata) => children.push((path, metadata)),
            Err(error) => tracing::debug!(path = %path.display(), %error, "skipped library entry"),
        }
    }
    Ok(children)
}

fn sidecar(path: &Path, names: &HashMap<String, &Path>) -> Option<PathBuf> {
    let stem = path.file_stem()?.to_str()?.to_lowercase();
    PICTURES
        .iter()
        .find_map(|extension| names.get(&format!("{stem}.{extension}")))
        .map(|picture| picture.to_path_buf())
}

fn folder_picture(names: &HashMap<String, &Path>) -> Option<PathBuf> {
    FOLDER_PICTURES
        .iter()
        .find_map(|name| names.get(*name))
        .map(|picture| picture.to_path_buf())
}
