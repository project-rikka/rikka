use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};

const STAGING: &str = ".staging";

#[derive(Debug)]
pub struct Staging {
    path: PathBuf,
}

impl Staging {
    pub fn claim(root: &Path, key: &str) -> Result<Staging> {
        let folder = root.join(STAGING);
        fs::create_dir_all(&folder).map_err(Error::at(&folder))?;
        let staging = Staging {
            path: folder.join(key),
        };
        staging.clear()?;
        Ok(staging)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn clear(&self) -> Result<()> {
        match fs::symlink_metadata(&self.path) {
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
            Err(error) => Err(Error::at(&self.path)(error)),
            Ok(metadata) if metadata.is_dir() => {
                fs::remove_dir_all(&self.path).map_err(Error::at(&self.path))
            }
            Ok(_) => fs::remove_file(&self.path).map_err(Error::at(&self.path)),
        }
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        if let Err(error) = self.clear() {
            tracing::warn!("failed to clear staging folder: {error}");
        }
    }
}
