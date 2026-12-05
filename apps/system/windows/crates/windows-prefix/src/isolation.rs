use std::collections::HashSet;
use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result, io};
use crate::metadata::{DriveLetter, Grant, GrantTarget, UserFolder};
use crate::prefix::Prefix;

const UNIX_ROOT_DRIVE: char = 'z';

const VACANT_DRIVE: &str = "vacant";

pub(crate) fn vacant_target() -> PathBuf {
    Path::new("..").join(VACANT_DRIVE)
}

pub(crate) fn validate(grants: &[Grant]) -> Result<()> {
    let mut drives = HashSet::new();
    let mut folders = HashSet::new();
    for grant in grants {
        if !grant.host_path.is_absolute() {
            return Err(Error::RelativeGrant {
                path: grant.host_path.clone(),
            });
        }
        match grant.target {
            GrantTarget::Drive(letter) => {
                if !drives.insert(letter) {
                    return Err(Error::DuplicateDrive(letter));
                }
            }
            GrantTarget::UserFolder(folder) => {
                if !folders.insert(folder) {
                    return Err(Error::DuplicateFolder(folder));
                }
            }
        }
    }
    Ok(())
}

pub(crate) fn isolate(prefix: &Prefix, grants: &[Grant]) -> Result<()> {
    isolate_drives(prefix, grants)?;
    isolate_user_folders(prefix, grants)
}

fn isolate_drives(prefix: &Prefix, grants: &[Grant]) -> Result<()> {
    let dosdevices = prefix.dosdevices();
    let entries = fs::read_dir(&dosdevices).map_err(io("read", &dosdevices))?;
    for entry in entries {
        let entry = entry.map_err(io("read", &dosdevices))?;
        let Some(letter) = entry.file_name().to_str().and_then(drive_letter) else {
            continue;
        };
        let path = entry.path();
        let is_link = entry
            .file_type()
            .map_err(io("inspect", &path))?
            .is_symlink();
        let wanted = grants
            .iter()
            .find(|grant| grant.target == GrantTarget::Drive(letter));
        if is_link && !wanted.is_some_and(|grant| points_to(&path, &grant.host_path)) {
            fs::remove_file(&path).map_err(io("remove", &path))?;
        }
    }
    for grant in grants {
        if let GrantTarget::Drive(letter) = grant.target {
            link_drive(&dosdevices.join(letter.device_name()), &grant.host_path)?;
        }
    }
    let unix_root = DriveLetter::new(UNIX_ROOT_DRIVE)?;
    if !grants
        .iter()
        .any(|grant| grant.target == GrantTarget::Drive(unix_root))
    {
        let vacant = prefix.wine_prefix().join(VACANT_DRIVE);
        fs::create_dir_all(&vacant).map_err(io("create", &vacant))?;
        link_drive(&dosdevices.join(unix_root.device_name()), &vacant_target())?;
    }
    Ok(())
}

fn link_drive(path: &Path, target: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(found) if found.file_type().is_symlink() => {
            if points_to(path, target) {
                return Ok(());
            }
            fs::remove_file(path).map_err(io("remove", path))?;
        }
        Ok(_) => {
            return Err(Error::OccupiedDrive {
                path: path.to_path_buf(),
            });
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(io("inspect", path)(error)),
    }
    symlink(target, path).map_err(io("link", path))
}

fn isolate_user_folders(prefix: &Prefix, grants: &[Grant]) -> Result<()> {
    let granted = |folder: UserFolder| {
        grants
            .iter()
            .find(|grant| grant.target == GrantTarget::UserFolder(folder))
    };
    for folder in UserFolder::ALL {
        let inside_granted = UserFolder::ALL.into_iter().any(|outer| {
            outer != folder
                && granted(outer).is_some()
                && Path::new(folder.relative_path()).starts_with(outer.relative_path())
        });
        if inside_granted {
            continue;
        }
        let path = prefix.user_folder(folder);
        match granted(folder) {
            Some(grant) => link_folder(&path, &grant.host_path)?,
            None => own_folder(&path)?,
        }
    }
    Ok(())
}

fn link_folder(path: &Path, target: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(found) if found.file_type().is_symlink() => {
            if points_to(path, target) {
                return Ok(());
            }
            fs::remove_file(path).map_err(io("remove", path))?;
        }
        Ok(found) if found.is_dir() => {
            let mut entries = fs::read_dir(path).map_err(io("read", path))?;
            if entries.next().is_some() {
                return Err(Error::OccupiedFolder {
                    path: path.to_path_buf(),
                });
            }
            fs::remove_dir(path).map_err(io("remove", path))?;
        }
        Ok(_) => {
            return Err(Error::OccupiedFolder {
                path: path.to_path_buf(),
            });
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(io("create", parent))?;
            }
        }
        Err(error) => return Err(io("inspect", path)(error)),
    }
    symlink(target, path).map_err(io("link", path))
}

fn own_folder(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(found) if found.file_type().is_symlink() => {
            fs::remove_file(path).map_err(io("remove", path))?;
        }
        Ok(found) if found.is_dir() => return Ok(()),
        Ok(_) => {
            return Err(Error::OccupiedFolder {
                path: path.to_path_buf(),
            });
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(io("inspect", path)(error)),
    }
    fs::create_dir_all(path).map_err(io("create", path))
}

fn points_to(link: &Path, target: &Path) -> bool {
    fs::read_link(link).is_ok_and(|found| found == target)
}

pub(crate) fn drive_letter(name: &str) -> Option<DriveLetter> {
    let mut characters = name.chars();
    match (characters.next(), characters.next(), characters.next()) {
        (Some(letter), Some(':'), None) if letter.is_ascii_alphabetic() => {
            DriveLetter::new(letter).ok()
        }
        _ => None,
    }
}
