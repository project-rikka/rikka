use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use rikka_file_format::JsonFormat;
use serde::{Deserialize, Serialize};

use crate::error::{At, Error, Result};

const FORMAT: JsonFormat = JsonFormat::new("rikka-windows-base");
const MANIFEST: &str = "base.json";
const CONTENTS: JsonFormat = JsonFormat::new("rikka-windows-base-contents");
const CONTENTS_FILE: &str = "contents.json";
const STAGING_SUFFIX: &str = ".partial";

/// What a base is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// What people call it, such as `Windows 11 Pro`.
    pub name: String,
    pub edition: String,
    pub language: String,
    pub build: u32,
    pub revision: u32,
    pub bytes: u64,
}

impl Manifest {
    /// The name of its folder.
    pub fn id(&self) -> String {
        let id = format!(
            "{}.{}-{}-{}",
            self.build, self.revision, self.edition, self.language
        );
        id.to_lowercase().replace(
            |letter: char| !letter.is_ascii_alphanumeric() && letter != '.',
            "-",
        )
    }
}

/// An installed Windows, whose files nothing changes. People keep what is
/// different in theirs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Base {
    pub id: String,
    pub folder: PathBuf,
    pub manifest: Manifest,
    contents: u32,
}

impl Base {
    /// Counts up whenever installing takes more files of a Windows than before.
    const CONTENTS: u32 = 1;

    /// Whether it has all files of its Windows that programs are known to need.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.contents >= Self::CONTENTS
    }

    /// The folder drive C: starts as.
    pub fn drive(&self) -> PathBuf {
        self.folder.join(Bases::DRIVE)
    }

    /// Who may use its files.
    pub fn descriptors(&self) -> PathBuf {
        self.folder.join(Bases::DESCRIPTORS)
    }
}

/// A folder with installed Windows.
#[derive(Clone, Debug)]
pub struct Bases {
    folder: PathBuf,
}

impl Bases {
    pub const DRIVE: &str = "drive_c";
    pub const DESCRIPTORS: &str = "descriptors";

    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self {
            folder: folder.into(),
        }
    }

    /// Changes whenever an installed one comes or goes.
    #[must_use]
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    pub fn list(&self) -> Vec<Base> {
        let entries = fs::read_dir(&self.folder).into_iter().flatten().flatten();
        let mut bases: Vec<_> = entries
            .filter_map(|entry| self.get(entry.file_name().to_str()?).ok())
            .collect();
        bases.sort_by_key(|base| {
            let Manifest {
                build, revision, ..
            } = base.manifest;
            std::cmp::Reverse((build, revision))
        });
        bases
    }

    pub fn get(&self, id: &str) -> Result<Base> {
        if id.is_empty() || id.starts_with('.') || id.contains('/') {
            return Err(Error::NoBase(id.to_owned()));
        }
        let folder = self.folder.join(id);
        if !folder.join(MANIFEST).is_file() {
            return Err(Error::NoBase(id.to_owned()));
        }
        Ok(Base {
            id: id.to_owned(),
            manifest: FORMAT.load(folder.join(MANIFEST))?,
            contents: known_contents(&folder.join(CONTENTS_FILE))?,
            folder,
        })
    }

    /// Where a base is put together.
    pub fn staging(&self, id: &str) -> PathBuf {
        self.folder.join(format!(".{id}{STAGING_SUFFIX}"))
    }

    /// Whether an installation was broken off that can go on.
    pub fn has_partial(&self) -> bool {
        let mut entries = fs::read_dir(&self.folder).into_iter().flatten().flatten();
        entries.any(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .ends_with(STAGING_SUFFIX)
        })
    }

    /// Takes in a base that was put together.
    pub fn adopt(&self, id: &str, manifest: &Manifest) -> Result<Base> {
        let staging = self.staging(id);
        describe(&staging, manifest)?;
        let folder = self.folder.join(id);
        rikka_fs::rename_new(&staging, &folder).at(&folder)?;
        self.get(id)
    }

    /// Notes that a base now has the files it lacked.
    pub fn complete(&self, id: &str, manifest: &Manifest) -> Result<Base> {
        describe(&self.get(id)?.folder, manifest)?;
        self.get(id)
    }

    /// Forgets installations that were broken off.
    pub fn remove_partial(&self) -> Result<()> {
        for entry in fs::read_dir(&self.folder).into_iter().flatten().flatten() {
            if entry
                .file_name()
                .to_string_lossy()
                .ends_with(STAGING_SUFFIX)
            {
                remove_tree(&entry.path())?;
            }
        }
        Ok(())
    }

    /// Removes a base. Whoever calls this knows that nobody uses it.
    pub fn remove(&self, id: &str) -> Result<()> {
        let base = self.get(id)?;
        let doomed = self.staging(id);
        fs::rename(&base.folder, &doomed).at(&base.folder)?;
        remove_tree(&doomed)
    }
}

fn known_contents(file: &Path) -> Result<u32> {
    match CONTENTS.load(file) {
        Err(rikka_file_format::Error::Read { source, .. })
            if source.kind() == io::ErrorKind::NotFound =>
        {
            Ok(0)
        }
        contents => Ok(contents?),
    }
}

fn describe(folder: &Path, manifest: &Manifest) -> Result<()> {
    FORMAT.save(folder.join(MANIFEST), manifest)?;
    CONTENTS.save(folder.join(CONTENTS_FILE), &Base::CONTENTS)?;
    Ok(())
}

pub(crate) fn remove_tree(folder: &Path) -> Result<()> {
    fs::remove_dir_all(folder).at(folder)
}
