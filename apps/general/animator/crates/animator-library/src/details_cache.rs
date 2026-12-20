use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use rikka_file_format::{BinaryFormat, DecodeError, Reader, Writer};

use crate::details::Details;
use crate::entry::Stamp;

const FILE: &str = "animate/details.bin";
const FORMAT: BinaryFormat = BinaryFormat::new("rikka-animator-details", *b"RKANIDET");
const LEAST_RECORD_BYTES: usize = 4 + 8 + 8 + 4 + 1;
const NANOS_PER_SECOND: u32 = 1_000_000_000;
const MEMBER_SEPARATOR: u8 = 0;

pub(crate) struct DetailsCache {
    file: Option<PathBuf>,
    records: HashMap<Box<[u8]>, Record>,
}

struct Record {
    stamp: Stamp,
    details: Details,
}

pub(crate) struct Remembered<'a> {
    pub(crate) path: &'a Path,
    pub(crate) member: Option<&'a str>,
    pub(crate) stamp: Stamp,
    pub(crate) details: &'a Details,
}

impl DetailsCache {
    pub(crate) fn standard() -> DetailsCache {
        match rikka_dirs::Paths::resolve() {
            Ok(paths) => DetailsCache::open(paths.cache_dir().join(FILE)),
            Err(error) => {
                tracing::warn!(%error, "library details are probed again at every start");
                DetailsCache {
                    file: None,
                    records: HashMap::new(),
                }
            }
        }
    }

    fn open(file: PathBuf) -> DetailsCache {
        let records = match std::fs::read(&file) {
            Ok(bytes) => decode(&bytes).unwrap_or_else(|error| {
                tracing::debug!(%error, path = %file.display(), "ignoring an unreadable details cache");
                HashMap::new()
            }),
            Err(error) if error.kind() == ErrorKind::NotFound => HashMap::new(),
            Err(error) => {
                tracing::warn!(%error, path = %file.display(), "failed to read the details cache");
                HashMap::new()
            }
        };
        DetailsCache {
            file: Some(file),
            records,
        }
    }

    pub(crate) fn details(
        &self,
        path: &Path,
        member: Option<&str>,
        stamp: Stamp,
    ) -> Option<&Details> {
        self.records
            .get(key(path, member).as_slice())
            .filter(|record| record.stamp == stamp)
            .map(|record| &record.details)
    }

    pub(crate) fn save<'a>(&mut self, remembered: impl Iterator<Item = Remembered<'a>>) {
        let Some(file) = &self.file else {
            return;
        };
        for remembered in remembered {
            self.records.insert(
                key(remembered.path, remembered.member).into_boxed_slice(),
                Record {
                    stamp: remembered.stamp,
                    details: remembered.details.clone(),
                },
            );
        }
        let dated: Vec<(&[u8], &Record, Duration)> = self
            .records
            .iter()
            .filter_map(|(key, record)| {
                let since = record
                    .stamp
                    .modified
                    .duration_since(SystemTime::UNIX_EPOCH)
                    .ok()?;
                Some((&**key, record, since))
            })
            .collect();
        let mut bytes = Vec::new();
        let mut out = Writer::new(&mut bytes);
        FORMAT.write_header(&mut out);
        out.count64(dated.len());
        for (key, record, since) in &dated {
            out.bytes(key);
            out.put(&record.stamp.size);
            out.put(&since.as_secs());
            out.put(&since.subsec_nanos());
            out.put(&record.details);
        }
        if let Err(error) = rikka_fs::Replace::new(file).unsynced().write(&bytes) {
            tracing::warn!(%error, path = %file.display(), "failed to write the details cache");
        }
    }
}

fn key(path: &Path, member: Option<&str>) -> Vec<u8> {
    let mut key = path.as_os_str().as_encoded_bytes().to_vec();
    if let Some(member) = member {
        key.push(MEMBER_SEPARATOR);
        key.extend_from_slice(member.as_bytes());
    }
    key
}

fn decode(bytes: &[u8]) -> Result<HashMap<Box<[u8]>, Record>, DecodeError> {
    let mut input = Reader::new(bytes);
    FORMAT.read_header(&mut input)?;
    let count = input.count64(LEAST_RECORD_BYTES)?;
    let mut records = HashMap::with_capacity(count);
    for _ in 0..count {
        let path = Box::from(input.bytes()?);
        let size = input.get::<u64>()?;
        let seconds = input.get::<u64>()?;
        let nanos = input.get::<u32>()?;
        let modified = (nanos < NANOS_PER_SECOND)
            .then(|| SystemTime::UNIX_EPOCH.checked_add(Duration::new(seconds, nanos)))
            .flatten()
            .ok_or(DecodeError::Malformed("impossible modification time"))?;
        let details = input.get::<Details>()?;
        records.insert(
            path,
            Record {
                stamp: Stamp { size, modified },
                details,
            },
        );
    }
    input.finish()?;
    Ok(records)
}
