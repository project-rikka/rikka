use std::fs::Metadata;
use std::path::{Path, PathBuf};

use crate::discovery::stamp::FileStamp;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Witness {
    pub(crate) path: PathBuf,
    pub(crate) stamp: Option<FileStamp>,
}

impl Witness {
    pub(crate) fn observe(path: &Path) -> (Witness, Option<Metadata>) {
        let metadata = std::fs::metadata(path).ok();
        let stamp = metadata
            .as_ref()
            .and_then(|metadata| FileStamp::of_path(path, metadata).ok());
        let witness = Witness {
            path: path.to_owned(),
            stamp,
        };
        (witness, metadata)
    }

    pub(crate) fn of(path: &Path, metadata: &Metadata) -> Witness {
        Witness {
            path: path.to_owned(),
            stamp: FileStamp::of_path(path, metadata).ok(),
        }
    }

    pub(crate) fn holds(&self) -> bool {
        Witness::observe(&self.path).0.stamp == self.stamp
    }
}
