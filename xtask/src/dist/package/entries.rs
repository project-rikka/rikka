use std::collections::BTreeMap;
use std::collections::btree_map::Entry as Slot;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

const LIBRARY_EXTENSION: &str = ".dll";
const PROGRAM_EXTENSION: &str = ".exe";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Executable,
    Data,
}

impl Mode {
    fn of(entry: &str) -> Mode {
        match is_binary(&entry.to_ascii_lowercase()) {
            true => Mode::Executable,
            false => Mode::Data,
        }
    }
}

fn is_binary(lower: &str) -> bool {
    lower.ends_with(PROGRAM_EXTENSION) || lower.ends_with(LIBRARY_EXTENSION)
}

#[derive(Debug)]
pub(crate) struct Entry {
    pub(crate) name: String,
    pub(crate) source: PathBuf,
    pub(crate) mode: Mode,
}

#[derive(Debug, Default)]
pub(crate) struct Entries(BTreeMap<String, Entry>);

impl Entries {
    pub(crate) fn program(&mut self, source: &Path, entry: &str) -> Result<()> {
        if !entry.to_ascii_lowercase().ends_with(PROGRAM_EXTENSION) || entry.contains('/') {
            bail!("program entry {entry} is not an .exe at the archive root");
        }
        self.file(source, entry)
    }

    pub(crate) fn file(&mut self, source: &Path, entry: &str) -> Result<()> {
        check_entry(entry)?;
        let metadata = std::fs::metadata(source)
            .with_context(|| format!("failed to read {}", source.display()))?;
        if !metadata.is_file() {
            bail!("{} is not a file", source.display());
        }
        self.insert(entry.to_owned(), source.to_owned())
    }

    pub(crate) fn tree(&mut self, source: &Path, entry: &str) -> Result<()> {
        self.walk(source, entry)
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &Entry> {
        self.0.values()
    }

    pub(crate) fn binaries(&self) -> impl Iterator<Item = &Entry> {
        self.iter()
            .filter(|entry| is_binary(&entry.name.to_ascii_lowercase()))
    }

    pub(crate) fn shipped_libraries(&self) -> impl Iterator<Item = String> {
        self.iter().filter_map(|entry| {
            let lower = entry.name.to_ascii_lowercase();
            lower.ends_with(LIBRARY_EXTENSION).then_some(lower)
        })
    }

    fn walk(&mut self, directory: &Path, prefix: &str) -> Result<()> {
        let mut children = std::fs::read_dir(directory)
            .with_context(|| format!("failed to list {}", directory.display()))?
            .map(|child| child.map(|child| child.path()))
            .collect::<std::io::Result<Vec<_>>>()
            .with_context(|| format!("failed to list {}", directory.display()))?;
        children.sort();
        for child in children {
            let Some(name) = child.file_name().and_then(|name| name.to_str()) else {
                bail!("{} has a name that is not UTF-8", child.display());
            };
            let entry = format!("{prefix}/{name}");
            check_entry(&entry)?;
            let metadata = std::fs::metadata(&child)
                .with_context(|| format!("failed to read {}", child.display()))?;
            if metadata.is_dir() {
                self.walk(&child, &entry)?;
            } else if metadata.is_file() {
                self.insert(entry, child)?;
            } else {
                bail!("{} is neither a file nor a directory", child.display());
            }
        }
        Ok(())
    }

    fn insert(&mut self, name: String, source: PathBuf) -> Result<()> {
        let folded = name.to_lowercase();
        match self.0.entry(folded) {
            Slot::Vacant(slot) => {
                let mode = Mode::of(&name);
                slot.insert(Entry { name, source, mode });
                Ok(())
            }
            Slot::Occupied(slot) => bail!(
                "{name} from {} clashes with {}",
                source.display(),
                slot.get().name
            ),
        }
    }
}

fn check_entry(entry: &str) -> Result<()> {
    let valid = !entry.starts_with('/')
        && !entry.ends_with('/')
        && !entry.contains('\\')
        && entry
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..");
    match valid {
        true => Ok(()),
        false => bail!("entry {entry:?} is not a relative path"),
    }
}
