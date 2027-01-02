use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rikka_nt_hive::folded;
use rikka_nt_layers::{Foundation, Layers};

use crate::folder_names::FolderNames;

#[derive(Debug)]
pub(crate) struct Volume {
    layers: Arc<Layers>,
    provided: Vec<Provided>,
    names: Arc<FolderNames>,
}

#[derive(Debug)]
struct Provided {
    place: String,
    folded: String,
    file: PathBuf,
}

fn parts(path: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    for part in path.split('\\').filter(|part| !part.is_empty()) {
        match part {
            "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    parts
}

fn joined(folder: &Path, parts: &[&str]) -> PathBuf {
    let mut path = folder.to_owned();
    path.extend(parts);
    path
}

impl Volume {
    pub(crate) fn new(root: impl Into<PathBuf>) -> Self {
        Self::layered(root, None)
    }

    pub(crate) fn layered(root: impl Into<PathBuf>, base: Option<Foundation>) -> Self {
        Self {
            layers: Arc::new(Layers::new(root.into(), base)),
            provided: Vec::new(),
            names: Arc::default(),
        }
    }

    pub(crate) fn beside(&self, root: impl Into<PathBuf>) -> Self {
        Self {
            names: self.names.clone(),
            ..Self::new(root)
        }
    }

    pub(crate) fn names(&self) -> &FolderNames {
        &self.names
    }

    pub(crate) fn root(&self) -> &Path {
        self.layers.top()
    }

    pub(crate) fn layers(&self) -> &Arc<Layers> {
        &self.layers
    }

    pub(crate) fn serial(&self) -> u32 {
        const OF_NONE: u32 = 0x524b_4b41;
        rustix::fs::statvfs(self.root())
            .map(|volume| (volume.f_fsid ^ volume.f_fsid >> 32) as u32)
            .ok()
            .filter(|serial| *serial != 0)
            .unwrap_or(OF_NONE)
    }

    pub(crate) fn provide(&mut self, path: &str, file: PathBuf) {
        self.provided.push(Provided {
            place: path.to_owned(),
            folded: folded(path),
            file,
        });
    }

    pub(crate) fn provides(&self, file: &Path) -> bool {
        self.provided.iter().any(|provided| provided.file == file)
    }

    fn provided(&self, parts: &[&str]) -> Option<&PathBuf> {
        let last = folded(parts.last()?);
        let mut provided = self.provided.iter();
        let found = provided.find(|provided| {
            let is_name = provided.folded.rsplit('\\').next() == Some(last.as_str());
            is_name && folded(&parts.join("\\")) == provided.folded
        })?;
        Some(&found.file)
    }

    pub(crate) fn resolve(&self, path: &str) -> PathBuf {
        let parts = parts(path);
        match self.provided(&parts) {
            Some(file) => file.clone(),
            None => self.find(self.root(), &parts),
        }
    }

    pub(crate) fn place(&self, path: &str) -> PathBuf {
        let path = self.resolve(path);
        self.layers.actual(&path).into_owned()
    }

    pub(crate) fn resolve_below(&self, folder: &Path, path: &str) -> PathBuf {
        self.find(folder, &parts(path))
    }

    fn find(&self, root: &Path, parts: &[&str]) -> PathBuf {
        let exact = joined(root, parts);
        let exact = match self.layers.direct(&exact) {
            Cow::Borrowed(_) => exact,
            Cow::Owned(direct) => direct,
        };
        if self.layers.exists(&exact) {
            return exact;
        }
        for depth in (0..parts.len()).rev() {
            let mut found = joined(root, &parts[..depth]);
            let found_folder = self.layers.followed(&found);
            let Ok(mut entry) = self.names.find(&self.layers, &found_folder, parts[depth]) else {
                continue;
            };
            for (at, part) in parts.iter().enumerate().skip(depth) {
                if at > depth {
                    let folder = self.layers.followed(&found);
                    let names = self.names.find(&self.layers, &folder, part);
                    entry = names.unwrap_or_default();
                }
                match entry.take() {
                    Some(path) => found = path,
                    None => return joined(&found, &parts[at..]),
                }
            }
            return found;
        }
        exact
    }

    pub(crate) fn relative(&self, path: &Path) -> Option<String> {
        let mut provided = self.provided.iter();
        match provided.find(|provided| provided.file == path) {
            Some(provided) => Some(format!("\\{}", provided.place)),
            None => self.relative_to_root(path),
        }
    }

    fn relative_to_root(&self, path: &Path) -> Option<String> {
        let mut relative = String::new();
        for name in path.strip_prefix(self.root()).ok()? {
            relative.push('\\');
            relative.push_str(&name.to_string_lossy());
        }
        if relative.is_empty() {
            relative.push('\\');
        }
        Some(relative)
    }
}
