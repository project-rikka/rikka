use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rikka_file_format::Writer;

use crate::catalog::config::{CatalogConfig, Source};
use crate::config::Alias;
use crate::discovery::{FileStamp, Witness};
use crate::index::{IndexedFile, path};

pub(crate) const KEPT: usize = 4;

const RACY: Duration = Duration::from_secs(2);

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Snapshot {
    pub(crate) key: Vec<u8>,
    pub(crate) cwd: Option<PathBuf>,
    pub(crate) witnesses: Vec<Witness>,
    pub(crate) aliases: Vec<(String, Alias)>,
    pub(crate) files: Vec<Listed>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Listed {
    pub(crate) path: PathBuf,
    pub(crate) sealed: bool,
}

impl Snapshot {
    pub(crate) fn answers(&self, key: &[u8], cwd: Option<&Path>) -> bool {
        self.key == key && self.cwd.as_deref().is_none_or(|used| Some(used) == cwd)
    }

    /// Sealed files are checked too: their content never changes, but
    /// `nix-store --optimise` swaps one for a hard link to an identical file,
    /// which moves its inode, and `file_bytes` refuses a face whose stamp
    /// moved, so trusting the old stamp would leave every such face unloadable.
    pub(crate) fn holds(&self, indexed: &HashMap<PathBuf, IndexedFile>) -> bool {
        self.witnesses.iter().all(Witness::holds)
            && self.files.iter().all(|listed| {
                indexed
                    .get(&listed.path)
                    .is_some_and(|entry| still(&listed.path, &entry.stamp))
            })
    }

    pub(crate) fn is_settled(&self, stamps: &[FileStamp], started: SystemTime) -> bool {
        let Some(settled) = started
            .checked_sub(RACY)
            .and_then(|settled| settled.duration_since(UNIX_EPOCH).ok())
        else {
            return false;
        };
        self.witnesses
            .iter()
            .filter_map(|witness| witness.stamp.as_ref())
            .chain(stamps)
            .all(|stamp| stamp.modified_before(settled))
    }
}

pub(crate) fn key(config: &CatalogConfig) -> Option<Vec<u8>> {
    let mut key = Vec::new();
    let mut writer = Writer::new(&mut key);
    match &config.source {
        Source::Listed => writer.tag(0),
        Source::Fontconfig(file) => {
            writer.tag(1);
            writer.bytes(path::encode(file)?);
        }
        Source::System if cfg!(unix) => writer.tag(2),
        Source::System => return None,
    }
    let environment = &config.environment;
    #[cfg(unix)]
    let config_file = environment.config_file.as_deref();
    #[cfg(windows)]
    let config_file = None;
    for named in [
        environment.home.as_deref(),
        environment.config_home.as_deref(),
        environment.data_home.as_deref(),
        config_file,
    ] {
        writer.bytes(named.map_or(Some(&[][..]), path::encode)?);
    }
    for paths in [&environment.config_path, &config.font_dirs] {
        writer.count32(paths.len());
        for listed in paths {
            writer.bytes(path::encode(listed)?);
        }
    }
    Some(key)
}

fn still(path: &Path, stamp: &FileStamp) -> bool {
    std::fs::metadata(path)
        .ok()
        .and_then(|metadata| FileStamp::of_path(path, &metadata).ok())
        .is_some_and(|current| current.same_content(stamp))
}
