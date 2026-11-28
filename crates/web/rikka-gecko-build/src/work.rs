use std::path::PathBuf;

use tempfile::TempDir;

use crate::error::{Result, io};

const PREFIX: &str = "rikka-gecko-";

pub(crate) struct Work {
    root: TempDir,
}

impl Work {
    pub(crate) fn new() -> Result<Work> {
        let parent = std::env::temp_dir();
        let root = tempfile::Builder::new()
            .prefix(PREFIX)
            .tempdir_in(&parent)
            .map_err(io("create a work folder in", &parent))?;
        let work = Work { root };
        for folder in [work.home(), work.temporary(), work.state()] {
            std::fs::create_dir_all(&folder).map_err(io("create", &folder))?;
        }
        Ok(work)
    }

    pub(crate) fn firefox(&self) -> PathBuf {
        self.root.path().join("firefox")
    }

    pub(crate) fn objdir(&self) -> PathBuf {
        self.root.path().join("obj")
    }

    pub(crate) fn mozconfig(&self) -> PathBuf {
        self.root.path().join("mozconfig")
    }

    pub(crate) fn home(&self) -> PathBuf {
        self.root.path().join("home")
    }

    pub(crate) fn temporary(&self) -> PathBuf {
        self.root.path().join("tmp")
    }

    pub(crate) fn state(&self) -> PathBuf {
        self.root.path().join("mozbuild")
    }
}
