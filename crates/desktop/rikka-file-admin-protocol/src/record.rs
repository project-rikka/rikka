use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rikka_file_operations::{Entry, EntryKind, Link};
use serde::{Deserialize, Serialize};
use zvariant::Type;

const DIRECTORY: u8 = 0;
const FILE: u8 = 1;
const SPECIAL: u8 = 2;
const NANOS_PER_SECOND: u32 = 1_000_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct TimeRecord {
    known: bool,
    seconds: i64,
    nanos: u32,
}

impl From<Option<SystemTime>> for TimeRecord {
    fn from(time: Option<SystemTime>) -> Self {
        let Some(time) = time else {
            return Self {
                known: false,
                seconds: 0,
                nanos: 0,
            };
        };
        let (seconds, nanos) = match time.duration_since(UNIX_EPOCH) {
            Ok(after) => (
                i64::try_from(after.as_secs()).unwrap_or(i64::MAX),
                after.subsec_nanos(),
            ),
            Err(before) => {
                let before = before.duration();
                let whole = i64::try_from(before.as_secs()).unwrap_or(i64::MAX);
                match before.subsec_nanos() {
                    0 => (-whole, 0),
                    nanos => (-whole - 1, NANOS_PER_SECOND - nanos),
                }
            }
        };
        Self {
            known: true,
            seconds,
            nanos,
        }
    }
}

impl From<TimeRecord> for Option<SystemTime> {
    fn from(record: TimeRecord) -> Self {
        if !record.known || record.nanos >= NANOS_PER_SECOND {
            return None;
        }
        let nanos = Duration::from_nanos(u64::from(record.nanos));
        match u64::try_from(record.seconds) {
            Ok(seconds) => UNIX_EPOCH.checked_add(Duration::from_secs(seconds) + nanos),
            Err(_) => UNIX_EPOCH
                .checked_sub(Duration::from_secs(record.seconds.unsigned_abs()))?
                .checked_add(nanos),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct LinkRecord {
    present: bool,
    target: Vec<u8>,
    broken: bool,
}

impl From<Option<&Link>> for LinkRecord {
    fn from(link: Option<&Link>) -> Self {
        match link {
            Some(link) => Self {
                present: true,
                target: path_to_bytes(&link.target),
                broken: link.broken,
            },
            None => Self {
                present: false,
                target: Vec::new(),
                broken: false,
            },
        }
    }
}

impl From<LinkRecord> for Option<Link> {
    fn from(record: LinkRecord) -> Self {
        record.present.then(|| Link {
            target: path_from_bytes(record.target),
            broken: record.broken,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct EntryRecord {
    path: Vec<u8>,
    kind: u8,
    size: u64,
    modified: TimeRecord,
    created: TimeRecord,
    mode: u32,
    link: LinkRecord,
}

impl From<&Entry> for EntryRecord {
    fn from(entry: &Entry) -> Self {
        Self {
            path: path_to_bytes(&entry.path),
            kind: match entry.kind {
                EntryKind::Directory => DIRECTORY,
                EntryKind::File => FILE,
                EntryKind::Special => SPECIAL,
            },
            size: entry.size,
            modified: TimeRecord::from(entry.modified),
            created: TimeRecord::from(entry.created),
            mode: entry.mode,
            link: LinkRecord::from(entry.link.as_ref()),
        }
    }
}

impl From<EntryRecord> for Entry {
    fn from(record: EntryRecord) -> Self {
        let path = path_from_bytes(record.path);
        let name = path.file_name().map_or_else(
            || "/".to_owned(),
            |name| name.to_string_lossy().into_owned(),
        );
        Self {
            path,
            name,
            kind: match record.kind {
                DIRECTORY => EntryKind::Directory,
                FILE => EntryKind::File,
                _ => EntryKind::Special,
            },
            size: record.size,
            modified: record.modified.into(),
            created: record.created.into(),
            mode: record.mode,
            link: record.link.into(),
        }
    }
}

#[must_use]
pub fn path_to_bytes(path: &Path) -> Vec<u8> {
    path.as_os_str().as_bytes().to_vec()
}

#[must_use]
pub fn path_from_bytes(bytes: Vec<u8>) -> PathBuf {
    PathBuf::from(OsString::from_vec(bytes))
}
