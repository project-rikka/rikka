use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use windows_prefix::{Prefix, UserFolder};

use crate::detection::{Detection, detect};
use crate::error::{Result, io};

const SHORTCUT_EXTENSION: &str = "lnk";

const MAX_DEPTH: usize = 8;

const MAX_SHORTCUTS: usize = 4096;

const PUBLIC_DESKTOP: &str = "users/Public/Desktop";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Place {
    CommonStartMenu,
    UserStartMenu,
    CommonDesktop,
    UserDesktop,
}

impl Place {
    const ALL: [Place; 4] = [
        Place::CommonStartMenu,
        Place::UserStartMenu,
        Place::CommonDesktop,
        Place::UserDesktop,
    ];

    fn folder(self, prefix: &Prefix) -> PathBuf {
        match self {
            Place::CommonStartMenu => prefix.common_start_menu(),
            Place::UserStartMenu => prefix.user_start_menu(),
            Place::CommonDesktop => prefix.drive_c().join(PUBLIC_DESKTOP),
            Place::UserDesktop => prefix.user_folder(UserFolder::Desktop),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Shortcut {
    pub(crate) place: Place,
    pub(crate) folder: Option<String>,
    pub(crate) stamp: Stamp,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Stamp {
    length: u64,
    modified: Option<SystemTime>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    shortcuts: BTreeMap<PathBuf, Shortcut>,
}

impl Snapshot {
    pub fn take(prefix: &Prefix) -> Result<Snapshot> {
        let mut shortcuts = BTreeMap::new();
        for place in Place::ALL {
            let root = place.folder(prefix);
            walk(&root, &root, place, 0, &mut shortcuts)?;
        }
        Ok(Snapshot { shortcuts })
    }

    #[must_use]
    pub fn new_since(&self, older: &Snapshot) -> Snapshot {
        Snapshot {
            shortcuts: self
                .shortcuts
                .iter()
                .filter(|(path, shortcut)| {
                    older
                        .shortcuts
                        .get(*path)
                        .is_none_or(|known| known.stamp != shortcut.stamp)
                })
                .map(|(path, shortcut)| (path.clone(), shortcut.clone()))
                .collect(),
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.shortcuts.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.shortcuts.is_empty()
    }

    pub fn paths(&self) -> impl Iterator<Item = &Path> {
        self.shortcuts.keys().map(PathBuf::as_path)
    }

    #[must_use]
    pub fn detect(&self, prefix: &Prefix) -> Detection {
        detect(prefix, &self.shortcuts)
    }
}

fn walk(
    root: &Path,
    folder: &Path,
    place: Place,
    depth: usize,
    found: &mut BTreeMap<PathBuf, Shortcut>,
) -> Result<()> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) if error.kind() == ErrorKind::NotADirectory => return Ok(()),
        Err(error) => return Err(io("read", folder)(error)),
    };
    for entry in entries {
        let entry = entry.map_err(io("read", folder))?;
        let path = entry.path();
        let kind = entry.file_type().map_err(io("inspect", &path))?;
        if kind.is_dir() {
            if depth < MAX_DEPTH {
                walk(root, &path, place, depth + 1, found)?;
            }
            continue;
        }
        let is_shortcut = kind.is_file()
            && path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case(SHORTCUT_EXTENSION));
        if !is_shortcut || found.len() >= MAX_SHORTCUTS {
            continue;
        }
        let metadata = entry.metadata().map_err(io("inspect", &path))?;
        let parent = path
            .parent()
            .and_then(|parent| parent.strip_prefix(root).ok());
        let folder = parent
            .and_then(|parent| parent.file_name())
            .map(|name| name.to_string_lossy().into_owned());
        found.insert(
            path,
            Shortcut {
                place,
                folder,
                stamp: Stamp {
                    length: metadata.len(),
                    modified: metadata.modified().ok(),
                },
            },
        );
    }
    Ok(())
}
