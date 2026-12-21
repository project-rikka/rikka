use std::path::{Path, PathBuf};

use launcher_install::blocking;
use rikka_net::CancelToken;

use crate::archive;
use crate::error::{Error, Result};
use crate::fs;
use crate::manifest::Asset;
use crate::releases::Releases;
use crate::version::Version;

const FOLDER: &str = ".update";

const REPLACED: &str = "replaced";

const PARTIAL: &str = ".partial";

const ARCHIVE: &str = ".zip";

#[derive(Clone, Debug)]
pub struct Upgrades {
    install: PathBuf,
    folder: PathBuf,
}

enum Moved {
    Replaced(PathBuf),
    Placed(PathBuf),
}

impl Upgrades {
    pub fn beside(executable: &Path) -> Result<Upgrades> {
        let install = executable
            .parent()
            .ok_or_else(|| Error::NoFolder(executable.to_owned()))?;
        Ok(Upgrades {
            folder: install.join(FOLDER),
            install: install.to_owned(),
        })
    }

    #[must_use]
    pub fn staged(&self) -> Option<Version> {
        self.staged_versions().max()
    }

    pub async fn stage(
        &self,
        releases: &Releases,
        version: Version,
        asset: &Asset,
        cancel: CancelToken,
    ) -> Result<()> {
        let staged = self.folder.join(version.to_string());
        if staged.is_dir() {
            return Ok(());
        }
        std::fs::create_dir_all(&self.folder).map_err(Error::io(&self.folder))?;
        let archive = self.folder.join(format!("{version}{ARCHIVE}"));
        releases
            .download(version, asset, &archive, cancel, |_| {})
            .await?;
        let partial = self.folder.join(format!("{version}{PARTIAL}"));
        fs::remove(&partial)?;
        let (from, into) = (archive.clone(), partial.clone());
        blocking(move || archive::extract(&from, &into)).await?;
        std::fs::remove_file(&archive).map_err(Error::io(&archive))?;
        std::fs::rename(&partial, &staged).map_err(Error::io(&staged))?;
        for older in self.staged_versions().filter(|older| *older < version) {
            fs::remove(&self.folder.join(older.to_string()))?;
        }
        Ok(())
    }

    pub fn apply(&self, running: Version) -> Result<Option<Version>> {
        let Some(staged) = self.staged() else {
            return Ok(None);
        };
        let source = self.folder.join(staged.to_string());
        if staged <= running {
            fs::remove(&source)?;
            return Ok(None);
        }
        let replaced = self.folder.join(REPLACED).join(staged.to_string());
        fs::remove(&replaced)?;
        let mut files = Vec::new();
        collect(&source, Path::new(""), &mut files)?;
        files.sort();
        let mut moved = Vec::new();
        if let Err(error) = swap(&self.install, &source, &replaced, &files, &mut moved) {
            undo(&self.install, &source, &replaced, &moved);
            return Err(error);
        }
        fs::remove(&source)?;
        Ok(Some(staged))
    }

    pub fn clean(&self) {
        fs::discard(&self.folder.join(REPLACED));
    }

    fn staged_versions(&self) -> impl Iterator<Item = Version> {
        std::fs::read_dir(&self.folder)
            .into_iter()
            .flatten()
            .filter_map(|entry| {
                let entry = entry.ok()?;
                let version = entry.file_name().to_str()?.parse::<Version>().ok()?;
                entry.path().is_dir().then_some(version)
            })
    }
}

fn swap(
    install: &Path,
    source: &Path,
    replaced: &Path,
    files: &[PathBuf],
    moved: &mut Vec<Moved>,
) -> Result<()> {
    for relative in files {
        let target = install.join(relative);
        if target.exists() {
            let aside = replaced.join(relative);
            create_parent(&aside)?;
            std::fs::rename(&target, &aside).map_err(Error::io(&target))?;
            moved.push(Moved::Replaced(relative.clone()));
        }
        create_parent(&target)?;
        std::fs::rename(source.join(relative), &target).map_err(Error::io(&target))?;
        moved.push(Moved::Placed(relative.clone()));
    }
    Ok(())
}

fn undo(install: &Path, source: &Path, replaced: &Path, moved: &[Moved]) {
    for step in moved.iter().rev() {
        let (from, to) = match step {
            Moved::Placed(relative) => (install.join(relative), source.join(relative)),
            Moved::Replaced(relative) => (replaced.join(relative), install.join(relative)),
        };
        if let Err(error) = std::fs::rename(&from, &to) {
            tracing::error!(
                "failed to restore {} from {}: {error}",
                to.display(),
                from.display()
            );
        }
    }
}

fn collect(root: &Path, relative: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    let folder = root.join(relative);
    for entry in std::fs::read_dir(&folder).map_err(Error::io(&folder))? {
        let entry = entry.map_err(Error::io(&folder))?;
        let path = relative.join(entry.file_name());
        match entry.file_type().map_err(Error::io(entry.path()))?.is_dir() {
            true => collect(root, &path, files)?,
            false => files.push(path),
        }
    }
    Ok(())
}

fn create_parent(path: &Path) -> Result<()> {
    match path.parent() {
        Some(parent) => std::fs::create_dir_all(parent).map_err(Error::io(parent)),
        None => Ok(()),
    }
}
