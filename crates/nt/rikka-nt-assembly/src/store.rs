use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::{fs, io};

use rikka_nt_image::{Image, Resources};

use crate::index::Index;
use crate::{Error, Identity, Manifest, Program, Result, Version};

/// An installed assembly.
#[derive(Clone, Debug)]
pub struct Assembly {
    pub manifest: Manifest,
    /// Where its manifest lies as Windows programs name it.
    pub manifest_path: String,
    /// The name of its folder below `WinSxS`, or nothing for one that came with
    /// the program.
    pub folder: Option<String>,
    /// The folder of its libraries as Windows programs name it, with the
    /// separator at the end.
    pub directory: String,
}

/// The shared assemblies of a Windows installation.
#[derive(Clone, Debug)]
pub struct Store {
    roots: Vec<PathBuf>,
    index: Option<PathBuf>,
}

const DIRECTORY: &str = "C:\\Windows\\WinSxS\\";
const MANIFESTS: &str = "Manifests";
const MANIFEST_SUFFIX: &str = ".manifest";
const NEUTRAL: &str = "none";
const ADDED: &str = "Fusion";

struct Found {
    version: Version,
    manifest: PathBuf,
    shown: String,
    folder: String,
}

fn names_in(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect()
}

fn shortened(name: &str) -> Cow<'_, str> {
    const LONGEST: usize = 40;
    const KEPT: usize = 19;
    if name.len() <= LONGEST || !name.is_ascii() {
        return name.into();
    }
    format!("{}..{}", &name[..KEPT], &name[name.len() - KEPT..]).into()
}

impl Store {
    /// The store in the folders that make up `WinSxS`.
    pub fn new(roots: impl IntoIterator<Item = PathBuf>) -> Self {
        Self {
            roots: roots.into_iter().collect(),
            index: None,
        }
    }

    /// Keeps the names of the manifests in order in `folder`, which makes
    /// searches fast.
    pub fn indexed_in(self, folder: impl Into<PathBuf>) -> Self {
        Self {
            index: Some(folder.into()),
            ..self
        }
    }

    fn manifests(&self, prefix: &str) -> Result<Vec<(PathBuf, String)>> {
        let mut manifests = Vec::new();
        for root in &self.roots {
            let folder = root.join(MANIFESTS);
            let found = match &self.index {
                Some(kept_in) => {
                    Index::of(&folder, kept_in).and_then(|index| index.starting_with(prefix))
                }
                None => fs::read_dir(&folder).map(|entries| {
                    let names = entries.flatten().map(|entry| entry.file_name());
                    names.filter_map(|name| name.into_string().ok()).collect()
                }),
            };
            let names = match found {
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                found => found.map_err(|source| Error::Read {
                    path: folder.clone(),
                    source,
                })?,
            };
            manifests.extend(names.into_iter().map(|name| (folder.clone(), name)));
        }
        Ok(manifests)
    }

    /// The newest assembly that satisfies `wanted` for a program of
    /// `architecture`.
    pub fn find(&self, wanted: &Identity, architecture: &str) -> Result<Assembly> {
        let missing = || Error::NotInstalled(wanted.to_string());
        let architecture = match wanted.architecture.as_deref() {
            None | Some("*") => architecture,
            Some(architecture) => architecture,
        };
        let token = wanted.public_key_token.as_deref().unwrap_or(NEUTRAL);
        let prefix = format!("{architecture}_{}_{token}_", shortened(&wanted.name)).to_lowercase();
        let serviced = self
            .manifests(&prefix)?
            .into_iter()
            .filter_map(|(manifests, file)| {
                let folder = file.strip_suffix(MANIFEST_SUFFIX)?.to_owned();
                let rest = folder.get(..prefix.len())?.eq_ignore_ascii_case(&prefix);
                let mut parts = folder.get(prefix.len()..)?.split('_');
                let version: Version = parts.next()?.parse().ok()?;
                let language = parts.next()?;
                let is_wanted = rest
                    && version.satisfies(wanted.version)
                    && language.eq_ignore_ascii_case(NEUTRAL);
                is_wanted.then(|| Found {
                    version,
                    manifest: manifests.join(&file),
                    shown: format!("{MANIFESTS}\\{file}"),
                    folder,
                })
            });
        let added = self.added(&prefix, wanted.version);
        let newest = serviced
            .chain(added)
            .max_by_key(|found| found.version)
            .ok_or_else(missing)?;
        Ok(Assembly {
            manifest: read_manifest(&newest.manifest)?,
            manifest_path: format!("{DIRECTORY}{}", newest.shown),
            directory: format!("{DIRECTORY}{}\\", newest.folder),
            folder: Some(newest.folder),
        })
    }

    fn added(&self, prefix: &str, wanted: Version) -> Vec<Found> {
        let family = format!("{prefix}{NEUTRAL}_");
        let [major, minor, ..] = wanted.0;
        let mut found = Vec::new();
        for root in &self.roots {
            for name in names_in(&root.join(ADDED)) {
                let begins = name.get(..family.len());
                if !begins.is_some_and(|begins| begins.eq_ignore_ascii_case(&family)) {
                    continue;
                }
                let versions = format!("{ADDED}\\{name}\\{major}.{minor}");
                let folder = root
                    .join(ADDED)
                    .join(&name)
                    .join(format!("{major}.{minor}"));
                for name in names_in(&folder) {
                    let version = name.parse::<Version>().ok();
                    let version = version.filter(|version| version.satisfies(wanted));
                    let folder = folder.join(&name);
                    let file = { names_in(&folder).into_iter() }
                        .find(|file| file.to_lowercase().ends_with(MANIFEST_SUFFIX));
                    if let (Some(version), Some(file)) = (version, file) {
                        let shown = format!("{versions}\\{name}");
                        found.push(Found {
                            version,
                            manifest: folder.join(&file),
                            shown: format!("{shown}\\{file}"),
                            folder: shown,
                        });
                    }
                }
            }
        }
        found
    }
}

struct Place {
    folder: PathBuf,
    shown: String,
}

impl Place {
    fn within(&self, path: &str) -> Option<Self> {
        let mut place = Self {
            folder: self.folder.clone(),
            shown: self.shown.clone(),
        };
        for part in path.split(['\\', '/']).filter(|part| !part.is_empty()) {
            place.folder = named(&place.folder, part)?;
            place.shown = format!("{}{part}\\", place.shown);
        }
        Some(place)
    }
}

pub(crate) fn find_private(program: Program<'_>, wanted: &Identity) -> Option<Assembly> {
    let own = Place {
        folder: program.directory.to_owned(),
        shown: program.shown_directory.to_owned(),
    };
    find_in(&own, wanted).or_else(|| {
        let probed = program.probed_folders.iter();
        let mut places = probed.filter_map(|folder| own.within(folder));
        places.find_map(|place| find_in(&place, wanted))
    })
}

fn find_in(place: &Place, wanted: &Identity) -> Option<Assembly> {
    type Read = fn(&Path) -> Result<Manifest>;
    let (within, name) = wanted.name.rsplit_once('\\').unwrap_or(("", &wanted.name));
    let outer = place.within(within)?;
    let inner = outer.within(name);
    let places = [Some(outer), inner];
    let files: [(&str, Read); 2] = [("dll", read_embedded_manifest), ("manifest", read_manifest)];
    places.into_iter().flatten().find_map(|place| {
        files.iter().find_map(|(extension, read)| {
            let file = format!("{name}.{extension}");
            let manifest = read(&named(&place.folder, &file)?).ok()?;
            let is_wanted = manifest.identity.name.eq_ignore_ascii_case(&wanted.name)
                && manifest.identity.version.satisfies(wanted.version);
            is_wanted.then(|| Assembly {
                manifest,
                manifest_path: format!("{}{file}", place.shown),
                folder: None,
                directory: place.shown.clone(),
            })
        })
    })
}

fn named(folder: &Path, name: &str) -> Option<PathBuf> {
    let exact = folder.join(name);
    if exact.exists() {
        return Some(exact);
    }
    let entries = fs::read_dir(folder).ok()?.flatten();
    let mut names = entries.map(|entry| entry.file_name());
    let found = names.find(|entry| entry.to_string_lossy().eq_ignore_ascii_case(name))?;
    Some(folder.join(found))
}

fn read_embedded_manifest(path: &Path) -> Result<Manifest> {
    const MANIFEST: u16 = 24;
    let bytes = fs::read(path).map_err(|source| Error::Read {
        path: path.to_owned(),
        source,
    })?;
    let missing = || Error::NotInstalled(path.display().to_string());
    let image = Image::parse(&bytes)
        .and_then(|image| image.flatten())
        .map_err(|_| missing())?;
    let resources = Resources::of(image.bytes(), image.headers()).ok_or_else(missing)?;
    let text = resources.find(MANIFEST, None).ok_or_else(missing)?;
    Manifest::parse(&String::from_utf8_lossy(text))
}

fn read_manifest(path: &Path) -> Result<Manifest> {
    let bytes = fs::read(path).map_err(|source| Error::Read {
        path: path.to_owned(),
        source,
    })?;
    Manifest::parse(&String::from_utf8_lossy(&bytes))
}
