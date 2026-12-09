use std::collections::{BTreeMap, HashMap};
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};

use rikka_fs::{Replace, Staged};

use super::Scene;
use super::references::Reference;
use crate::error::{Error, Result};
use crate::paths::{common_folder, is_same_file};

const UNNAMED: &str = "file";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Collect {
    folder: PathBuf,
    name: OsString,
    document: Option<PathBuf>,
    companions: BTreeMap<PathBuf, Vec<PathBuf>>,
}

impl Collect {
    #[must_use]
    pub fn new(folder: impl Into<PathBuf>, name: impl Into<OsString>) -> Self {
        Self {
            folder: folder.into(),
            name: name.into(),
            document: None,
            companions: BTreeMap::new(),
        }
    }

    #[must_use]
    pub fn with_document(self, path: impl Into<PathBuf>) -> Self {
        Self {
            document: Some(path.into()),
            ..self
        }
    }

    #[must_use]
    pub fn with_companions(
        mut self,
        file: impl Into<PathBuf>,
        companions: impl IntoIterator<Item = PathBuf>,
    ) -> Self {
        let file = file.into();
        let folder = file.parent().map_or_else(PathBuf::new, Path::to_path_buf);
        let companions = companions
            .into_iter()
            .map(|companion| folder.join(companion));
        self.companions.entry(file).or_default().extend(companions);
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileCopy {
    pub from: PathBuf,
    pub to: PathBuf,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Collection {
    pub scene: Scene,
    pub copies: Vec<FileCopy>,
    path: PathBuf,
    rewrites: bool,
}

impl Collection {
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn write(&self) -> Result<()> {
        for copy in &self.copies {
            if is_same_file(&copy.from, &copy.to) {
                continue;
            }
            let copied = create_new(&copy.to, |staged| {
                io::copy(&mut File::open(&copy.from)?, staged).map(drop)
            });
            copied.map_err(|failure| match failure {
                Failure::Taken => Error::Taken(copy.to.clone()),
                Failure::Io(source) => Error::Copy {
                    from: copy.from.clone(),
                    to: copy.to.clone(),
                    source,
                },
            })?;
        }
        if self.rewrites {
            return self.scene.save(&self.path);
        }
        let json = self.scene.encode(&self.path)?;
        let written = create_new(&self.path, |staged| {
            io::Write::write_all(staged, json.as_bytes())
        });
        written.map_err(|failure| match failure {
            Failure::Taken => Error::Taken(self.path.clone()),
            Failure::Io(source) => Error::File(rikka_file_format::Error::Write {
                path: self.path.clone(),
                source,
            }),
        })
    }
}

enum Failure {
    Taken,
    Io(io::Error),
}

fn create_new(
    path: &Path,
    fill: impl FnOnce(&mut Staged) -> io::Result<()>,
) -> Result<(), Failure> {
    let mut staged = Replace::new(path).stage().map_err(Failure::Io)?;
    fill(&mut staged).map_err(Failure::Io)?;
    match staged.commit_unused([path.to_path_buf()]) {
        Ok(_) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Err(Failure::Taken),
        Err(error) => Err(Failure::Io(error)),
    }
}

impl Scene {
    pub fn collected(&self, collect: &Collect) -> Result<Collection> {
        let folder = std::path::absolute(&collect.folder).map_err(Error::Folder)?;
        let document = collect.document.as_deref();
        let mut plan = Plan {
            folder,
            origin: document.and_then(Path::parent),
            claimed: HashMap::new(),
            placed: HashMap::new(),
            copies: Vec::new(),
        };
        let (path, rewrites) = plan.reserve_scene(&collect.name, document);
        for reference in self.references()? {
            let companions = collect
                .companions
                .get(&reference.path)
                .map_or(&[][..], Vec::as_slice);
            plan.place(&reference, companions);
        }
        let mut scene = self.clone();
        scene.map_files(&mut |_, file| {
            plan.placed
                .get(file)
                .cloned()
                .unwrap_or_else(|| file.to_path_buf())
        })?;
        Ok(Collection {
            scene,
            copies: plan.copies,
            path,
            rewrites,
        })
    }
}

struct Plan<'a> {
    folder: PathBuf,
    origin: Option<&'a Path>,
    claimed: HashMap<PathBuf, PathBuf>,
    placed: HashMap<PathBuf, PathBuf>,
    copies: Vec<FileCopy>,
}

impl Plan<'_> {
    fn reserve_scene(&mut self, name: &OsStr, document: Option<&Path>) -> (PathBuf, bool) {
        let name = Path::new(name);
        let stem = name.file_stem().unwrap_or(OsStr::new(UNNAMED));
        let rewrites = |destination: &Path| {
            document.is_some_and(|document| is_same_file(document, destination))
        };
        let destination = (1..)
            .map(|number| self.folder.join(numbered(stem, name.extension(), number)))
            .find(|destination| !destination.exists() || rewrites(destination))
            .unwrap_or_else(|| self.folder.join(name));
        self.claimed
            .insert(destination.clone(), destination.clone());
        let rewrites = rewrites(&destination);
        (destination, rewrites)
    }

    fn place(&mut self, reference: &Reference, companions: &[PathBuf]) {
        if let Some(destination) = self.placed.get(&reference.path).cloned() {
            let base = destination
                .parent()
                .map_or_else(PathBuf::new, Path::to_path_buf);
            let root = reference.path.parent().unwrap_or(Path::new(""));
            for companion in companions {
                if let Ok(inside) = companion.strip_prefix(root)
                    && !self.placed.contains_key(companion)
                    && self.fits(companion, &base.join(inside))
                {
                    self.claim(companion, base.join(inside));
                }
            }
            return;
        }
        let group: Vec<&Path> = std::iter::once(reference.path.as_path())
            .chain(companions.iter().map(PathBuf::as_path))
            .collect();
        let root = common_folder(group.iter().copied());
        if let Some(inside) = self
            .origin
            .and_then(|origin| root.strip_prefix(origin).ok())
        {
            let base = self.folder.join(inside);
            if self.fits_group(&group, &root, &base) {
                self.claim_group(&group, &root, &base);
                return;
            }
        }
        let shelf = self.folder.join(reference.kind.folder());
        match companions.is_empty() {
            true => {
                let destination = self.free_file(&reference.path, &shelf);
                self.claim(&reference.path, destination);
            }
            false => {
                let name = root.file_name().map_or_else(
                    || reference.kind.folder().into(),
                    |name| name.to_os_string(),
                );
                let base = (1..)
                    .map(|number| shelf.join(numbered(&name, None, number)))
                    .find(|base| self.fits_group(&group, &root, base))
                    .unwrap_or_else(|| shelf.clone());
                self.claim_group(&group, &root, &base);
            }
        }
    }

    fn free_file(&self, source: &Path, shelf: &Path) -> PathBuf {
        let stem = source
            .file_stem()
            .map_or_else(|| UNNAMED.into(), |stem| stem.to_os_string());
        let extension = source.extension();
        (1..)
            .map(|number| shelf.join(numbered(&stem, extension, number)))
            .find(|destination| self.fits(source, destination))
            .unwrap_or_else(|| shelf.to_path_buf())
    }

    fn fits_group(&self, group: &[&Path], root: &Path, base: &Path) -> bool {
        group.iter().all(|file| match file.strip_prefix(root) {
            Ok(inside) => self.placed.contains_key(*file) || self.fits(file, &base.join(inside)),
            Err(_) => false,
        })
    }

    fn claim_group(&mut self, group: &[&Path], root: &Path, base: &Path) {
        for file in group {
            if self.placed.contains_key(*file) {
                continue;
            }
            if let Ok(inside) = file.strip_prefix(root) {
                self.claim(file, base.join(inside));
            }
        }
    }

    fn fits(&self, source: &Path, destination: &Path) -> bool {
        match self.claimed.get(destination) {
            Some(owner) => owner == source,
            None => !destination.exists() || is_same_file(source, destination),
        }
    }

    fn claim(&mut self, source: &Path, destination: PathBuf) {
        self.claimed
            .insert(destination.clone(), source.to_path_buf());
        self.placed
            .insert(source.to_path_buf(), destination.clone());
        self.copies.push(FileCopy {
            from: source.to_path_buf(),
            to: destination,
        });
    }
}

fn numbered(
    stem: &std::ffi::OsStr,
    extension: Option<&std::ffi::OsStr>,
    number: u32,
) -> std::ffi::OsString {
    let mut name = stem.to_os_string();
    if number > 1 {
        name.push(format!(" {number}"));
    }
    if let Some(extension) = extension {
        name.push(".");
        name.push(extension);
    }
    name
}
