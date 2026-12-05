use std::path::{Component, Path, PathBuf};

use windows_prefix::{Access, DriveLetter, Grant, GrantTarget, Prefix};

use crate::error::{Error, Result};

const RESERVED_DRIVES: [char; 4] = ['c', 's', 't', 'z'];

const FIRST_DRIVE: char = 'd';

const LAST_DRIVE: char = 'z';

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Prefix { windows_path: String },
    Host { path: PathBuf },
}

#[derive(Debug)]
pub(crate) struct Resolved {
    pub(crate) windows_path: String,
    pub(crate) cwd: PathBuf,
    pub(crate) install: Option<PathBuf>,
}

impl Target {
    pub(crate) fn host_folder(&self) -> Result<Option<&Path>> {
        match self {
            Target::Prefix { .. } => Ok(None),
            Target::Host { path } => {
                let folder = path
                    .parent()
                    .filter(|_| path.is_absolute() && path.file_name().is_some())
                    .filter(|_| !path.components().any(|part| part == Component::ParentDir))
                    .ok_or_else(|| Error::InvalidHostTarget(path.clone()))?;
                Ok(Some(folder))
            }
        }
    }

    pub(crate) fn resolve(
        &self,
        prefix: &Prefix,
        grants: &[Grant],
        working_directory: Option<&str>,
    ) -> Result<Resolved> {
        let mut resolved = self.resolve_program(prefix, grants)?;
        if let Some(directory) = working_directory {
            resolved.cwd = working_folder(prefix, grants, directory)?;
        }
        Ok(resolved)
    }

    fn resolve_program(&self, prefix: &Prefix, grants: &[Grant]) -> Result<Resolved> {
        match self {
            Target::Prefix { windows_path } => {
                let cwd = prefix
                    .to_unix_path(windows_path)
                    .and_then(|path| path.parent().map(Path::to_path_buf))
                    .filter(|folder| folder.is_dir())
                    .or_else(|| Some(prefix.drive_c()).filter(|folder| folder.is_dir()))
                    .unwrap_or_else(|| prefix.root().to_path_buf());
                Ok(Resolved {
                    windows_path: windows_path.clone(),
                    cwd,
                    install: None,
                })
            }
            Target::Host { path } => {
                let folder = self
                    .host_folder()?
                    .ok_or_else(|| Error::InvalidHostTarget(path.clone()))?;
                let (letter, host_path) = drive_covering(grants, folder)
                    .ok_or_else(|| Error::NotGranted(folder.to_path_buf()))?;
                let mut windows_path = format!("{}\\", letter);
                let relative = path
                    .strip_prefix(host_path)
                    .expect("the covering grant is an ancestor");
                let parts: Vec<String> = relative
                    .components()
                    .map(|part| part.as_os_str().to_string_lossy().into_owned())
                    .collect();
                windows_path.push_str(&parts.join("\\"));
                Ok(Resolved {
                    windows_path,
                    cwd: folder.to_path_buf(),
                    install: Some(folder.to_path_buf()),
                })
            }
        }
    }
}

fn working_folder(prefix: &Prefix, grants: &[Grant], directory: &str) -> Result<PathBuf> {
    let folder = prefix
        .to_unix_path(directory)
        .filter(|folder| folder.is_dir())
        .ok_or_else(|| Error::MissingWorkingDirectory(directory.to_owned()))?;
    let exposed = folder.starts_with(prefix.root())
        || grants
            .iter()
            .any(|grant| folder.starts_with(&grant.host_path));
    match exposed {
        true => Ok(folder),
        false => Err(Error::UnreachableWorkingDirectory(directory.to_owned())),
    }
}

pub(crate) fn drive_covering<'a>(
    grants: &'a [Grant],
    folder: &Path,
) -> Option<(DriveLetter, &'a Path)> {
    grants
        .iter()
        .filter_map(|grant| match grant.target {
            GrantTarget::Drive(letter) if folder.starts_with(&grant.host_path) => {
                Some((letter, grant.host_path.as_path()))
            }
            _ => None,
        })
        .max_by_key(|(_, host_path)| host_path.components().count())
}

pub(crate) fn folder_grant(grants: &[Grant], folder: &Path) -> Result<Option<Grant>> {
    if drive_covering(grants, folder).is_some() {
        return Ok(None);
    }
    let letter = (FIRST_DRIVE..=LAST_DRIVE)
        .filter(|letter| !RESERVED_DRIVES.contains(letter))
        .filter_map(|letter| DriveLetter::new(letter).ok())
        .find(|letter| {
            !grants
                .iter()
                .any(|grant| grant.target == GrantTarget::Drive(*letter))
        })
        .ok_or(Error::NoFreeDrive)?;
    Ok(Some(Grant {
        host_path: folder.to_path_buf(),
        access: Access::ReadWrite,
        target: GrantTarget::Drive(letter),
    }))
}
