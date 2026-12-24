use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};

use rikka_file_admin_protocol::{TimeRecord, path_to_bytes};
use rikka_file_operations::{Action, Attributes, Entry, Error, Result, Sink, Store};

use crate::admin::Admin;

impl Store for Admin {
    type Location = PathBuf;
    type Item = Entry;

    fn stat(&self, at: &PathBuf) -> Result<Entry, PathBuf> {
        Admin::stat(self, at)
    }

    fn walk(&self, at: &PathBuf) -> Result<Vec<Entry>, PathBuf> {
        self.list(at)
    }

    fn create_directory(&self, at: &PathBuf) -> Result<(), PathBuf> {
        self.call(at, "CreateDirectory", &(path_to_bytes(at),))
    }

    fn delete(&self, at: &PathBuf) -> Result<(), PathBuf> {
        self.call(at, "Delete", &(path_to_bytes(at),))
    }

    fn trash(&self, at: &PathBuf) -> Result<PathBuf, PathBuf> {
        Err(Error::Unsupported {
            at: at.clone(),
            action: Action::Trash,
        })
    }

    fn restore(&self, at: &PathBuf) -> Result<PathBuf, PathBuf> {
        Err(Error::Unsupported {
            at: at.clone(),
            action: Action::Restore,
        })
    }

    fn read(&self, at: &PathBuf) -> Result<Box<dyn Read + Send>, PathBuf> {
        let file = self
            .open_file(at)
            .map_err(|error| Error::from_io(&error, at))?;
        Ok(Box::new(BufReader::new(file)))
    }

    fn write(&self, at: &PathBuf) -> Result<Box<dyn Sink>, PathBuf> {
        let draft = self
            .stage(at, false)
            .map_err(|error| Error::from_io(&error, at))?;
        Ok(Box::new(draft))
    }

    fn link(&self, target: &Path, at: &PathBuf) -> Result<(), PathBuf> {
        self.call(at, "Link", &(path_to_bytes(target), path_to_bytes(at)))
    }

    fn set_attributes(&self, at: &PathBuf, attributes: Attributes) -> Result<(), PathBuf> {
        let modified = TimeRecord::from(attributes.modified());
        self.call(
            at,
            "SetAttributes",
            &(path_to_bytes(at), attributes.mode(), modified),
        )
    }

    fn can_rename_across(&self, from: &PathBuf, to: &PathBuf) -> bool {
        self.call(from, "CanMove", &(path_to_bytes(from), path_to_bytes(to)))
            .unwrap_or(false)
    }

    fn rename_across(&self, from: &PathBuf, to: &PathBuf) -> Result<(), PathBuf> {
        self.call(from, "Move", &(path_to_bytes(from), path_to_bytes(to)))
    }
}
