use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::isolation::{drive_letter, vacant_target};
use crate::metadata::UserFolder;
use crate::prefix::{Prefix, WINDOWS_USER};

const SYSTEM_DRIVE: char = 'c';

const DEVICE_PREFIXES: [&str; 2] = ["\\\\?\\", "\\??\\"];

struct Mapping {
    unix: PathBuf,
    windows: String,
}

impl Prefix {
    #[must_use]
    pub fn to_unix_path(&self, windows: &str) -> Option<PathBuf> {
        let windows = DEVICE_PREFIXES
            .iter()
            .find_map(|prefix| windows.strip_prefix(prefix))
            .unwrap_or(windows);
        let mut characters = windows.chars();
        let letter = characters.next().filter(char::is_ascii_alphabetic)?;
        if characters.next() != Some(':') {
            return None;
        }
        let root = self.drive_target(letter.to_ascii_lowercase())?;
        let mut path = root.clone();
        for component in windows[2..]
            .split(['\\', '/'])
            .filter(|component| !component.is_empty())
        {
            match component {
                "." => {}
                ".." => {
                    if path != root {
                        path.pop();
                    }
                }
                name => path = matching_child(&path, name),
            }
        }
        Some(path)
    }

    #[must_use]
    pub fn to_windows_path(&self, unix: &Path) -> Option<String> {
        if !unix.is_absolute() {
            return None;
        }
        let target = canonical(unix);
        let best = self
            .mappings()
            .into_iter()
            .filter(|mapping| target.starts_with(&mapping.unix))
            .max_by_key(|mapping| mapping.unix.components().count())?;
        let rest: Vec<String> = target
            .strip_prefix(&best.unix)
            .ok()?
            .components()
            .map(|component| component.as_os_str().to_string_lossy().into_owned())
            .collect();
        let mut windows = best.windows;
        for component in rest {
            if !windows.ends_with('\\') {
                windows.push('\\');
            }
            windows.push_str(&component);
        }
        Some(windows)
    }

    fn drive_target(&self, letter: char) -> Option<PathBuf> {
        let dosdevices = self.dosdevices();
        let target = fs::read_link(dosdevices.join(format!("{letter}:"))).ok()?;
        (target != vacant_target()).then(|| lexical(&dosdevices.join(target)))
    }

    fn mappings(&self) -> Vec<Mapping> {
        let mut mappings = Vec::new();
        if let Ok(entries) = fs::read_dir(self.dosdevices()) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let Some(name) = name.to_str() else { continue };
                let letter = match drive_letter(name) {
                    Some(letter) => letter.as_char(),
                    None if name.eq_ignore_ascii_case("c:") => SYSTEM_DRIVE,
                    None => continue,
                };
                if let Some(target) = self.drive_target(letter) {
                    mappings.push(Mapping {
                        unix: canonical(&target),
                        windows: format!("{}:\\", letter.to_ascii_uppercase()),
                    });
                }
            }
        }
        for folder in UserFolder::ALL {
            let link = self.user_folder(folder);
            if let Ok(target) = fs::read_link(&link) {
                let target = match link.parent() {
                    Some(parent) => parent.join(target),
                    None => target,
                };
                mappings.push(Mapping {
                    unix: canonical(&target),
                    windows: format!(
                        "C:\\users\\{WINDOWS_USER}\\{}",
                        folder.relative_path().replace('/', "\\")
                    ),
                });
            }
        }
        mappings
    }
}

fn matching_child(folder: &Path, name: &str) -> PathBuf {
    let exact = folder.join(name);
    if fs::symlink_metadata(&exact).is_ok() {
        return exact;
    }
    let lowered = name.to_lowercase();
    fs::read_dir(folder)
        .ok()
        .and_then(|entries| {
            entries.flatten().find(|entry| {
                entry
                    .file_name()
                    .to_str()
                    .is_some_and(|found| found.to_lowercase() == lowered)
            })
        })
        .map_or(exact, |entry| folder.join(entry.file_name()))
}

fn lexical(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::ParentDir => {
                normalized.pop();
            }
            Component::CurDir => {}
            other => normalized.push(other),
        }
    }
    normalized
}

fn canonical(path: &Path) -> PathBuf {
    let mut existing = path.to_path_buf();
    let mut missing = Vec::new();
    loop {
        if let Ok(resolved) = fs::canonicalize(&existing) {
            return missing
                .iter()
                .rev()
                .fold(resolved, |path: PathBuf, component| path.join(component));
        }
        match existing.components().next_back() {
            Some(Component::Normal(name)) => {
                missing.push(name.to_os_string());
                existing.pop();
            }
            _ => return path.to_path_buf(),
        }
    }
}
