use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use rikka_xdg::KeyFile;

use crate::directory::Directory;
use crate::index::{Entry, Index};
use crate::keys;

const INDEX: &str = "index.theme";

const GROUP: &str = "Icon Theme";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Extension {
    Svg,
    Svgz,
    Png,
}

impl Extension {
    pub(crate) const ALL: [Extension; 3] = [Extension::Svg, Extension::Svgz, Extension::Png];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Extension::Svg => "svg",
            Extension::Svgz => "svgz",
            Extension::Png => "png",
        }
    }

    pub(crate) fn from_name(name: &str) -> Option<Extension> {
        Extension::ALL
            .into_iter()
            .find(|extension| extension.name() == name)
    }
}

#[derive(Debug)]
pub(crate) struct Theme {
    inherits: Vec<String>,
    directories: Vec<Directory>,
    roots: Vec<PathBuf>,
    index: OnceLock<Index>,
}

impl Theme {
    pub(crate) fn read(name: &str, bases: &[PathBuf]) -> Option<Theme> {
        let mut indexed = false;
        let mut inherits: Vec<String> = Vec::new();
        let mut directories: Vec<Directory> = Vec::new();
        let mut roots: Vec<PathBuf> = Vec::new();

        for base in bases {
            let root = base.join(name);
            let Ok(text) = std::fs::read_to_string(root.join(INDEX)) else {
                if root.is_dir() {
                    roots.push(root);
                }
                continue;
            };
            roots.push(root);
            indexed = true;

            let file = KeyFile::parse(&text);
            let Some(theme) = file.group(GROUP) else {
                continue;
            };
            if inherits.is_empty() {
                inherits = keys::list(theme, "Inherits")
                    .into_iter()
                    .map(str::to_owned)
                    .collect();
            }
            for path in keys::list(theme, "Directories")
                .into_iter()
                .chain(keys::list(theme, "ScaledDirectories"))
            {
                if directories.iter().any(|listed| listed.path == path) {
                    continue;
                }
                let Some(group) = file.group(path) else {
                    continue;
                };
                directories.extend(Directory::read(path, group));
            }
        }

        indexed.then(|| Theme {
            inherits,
            directories,
            roots,
            index: OnceLock::new(),
        })
    }

    pub(crate) fn inherits(&self) -> &[String] {
        &self.inherits
    }

    pub(crate) fn index(&self) -> &Index {
        self.index
            .get_or_init(|| Index::build(&self.directories, &self.roots, None))
    }

    pub(crate) fn refreshed(&self) -> Theme {
        let index = OnceLock::new();
        if let Some(previous) = self.index.get() {
            let _ = index.set(Index::build(&self.directories, &self.roots, Some(previous)));
        }
        Theme {
            inherits: self.inherits.clone(),
            directories: self.directories.clone(),
            roots: self.roots.clone(),
            index,
        }
    }

    pub(crate) fn lookup(&self, name: &str, size: u32, scale: u32) -> Option<Arc<Path>> {
        let entries = self.index().entries(name);
        let mut closest: Option<(u32, Arc<Path>)> = None;
        let mut checked = None;
        for entry in &entries {
            if checked == Some(entry.directory) {
                continue;
            }
            let path = self.path(*entry, name);
            if !path.is_file() {
                continue;
            }
            checked = Some(entry.directory);
            let directory = &self.directories[entry.directory as usize];
            let icon = Arc::from(path);
            if directory.matches(size, scale) {
                return Some(icon);
            }
            let distance = directory.distance(size, scale);
            if closest
                .as_ref()
                .is_none_or(|(nearest, _)| distance < *nearest)
            {
                closest = Some((distance, icon));
            }
        }
        closest.map(|(_, icon)| icon)
    }

    fn path(&self, entry: Entry, name: &str) -> PathBuf {
        let extension = entry.extension.name();
        self.roots[entry.root as usize]
            .join(&self.directories[entry.directory as usize].path)
            .join(format!("{name}.{extension}"))
    }
}

pub(crate) fn lookup_pixmap(roots: &[PathBuf], name: &str) -> Option<Arc<Path>> {
    for root in roots {
        for extension in Extension::ALL {
            let path = root.join(format!("{name}.{}", extension.name()));
            if path.is_file() {
                return Some(Arc::from(path));
            }
        }
    }
    None
}
