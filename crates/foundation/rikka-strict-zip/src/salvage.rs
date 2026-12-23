use std::collections::BTreeMap;

use crate::packed::unpack;
use crate::record::{
    CENTRAL_BYTES, CENTRAL_SIGNATURE, Entry, LOCAL_BYTES, LOCAL_SIGNATURE, u16_at, u32_at,
};

/// What is left of a damaged archive.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Recovered {
    /// Entries whose bytes still match their checksum.
    pub intact: BTreeMap<String, Vec<u8>>,
    /// Names whose bytes are gone.
    pub lost: Vec<String>,
}

/// Collects every entry that still unpacks to its checksum, from local headers and from
/// whatever remains of the directory.
#[must_use]
pub fn salvage(file: &[u8]) -> Recovered {
    let mut recovered = Recovered::default();
    let mut place = 0;
    while let Some(found) = next(file, place) {
        place = match found.record(file) {
            Some(entry) => match recover(file, &entry) {
                Some(bytes) => {
                    let end = match found.kind {
                        Kind::Local => entry.end() as usize,
                        Kind::Central => found.at + CENTRAL_BYTES,
                    };
                    recovered.intact.entry(entry.name.into()).or_insert(bytes);
                    end
                }
                None => {
                    recovered.lost.push(entry.name.into());
                    found.at + LOCAL_SIGNATURE.len()
                }
            },
            None => found.at + LOCAL_SIGNATURE.len(),
        };
    }
    recovered.lost.sort_unstable();
    recovered.lost.dedup();
    recovered
        .lost
        .retain(|name| !recovered.intact.contains_key(name));
    recovered
}

#[derive(Clone, Copy)]
enum Kind {
    Local,
    Central,
}

struct Found {
    at: usize,
    kind: Kind,
}

impl Found {
    fn record(&self, file: &[u8]) -> Option<Entry> {
        let record = &file[self.at..];
        let (length, shared, offset) = match self.kind {
            Kind::Local => (LOCAL_BYTES, 4, u32::try_from(self.at).ok()?),
            Kind::Central => {
                let header = record.get(..CENTRAL_BYTES)?;
                (CENTRAL_BYTES, 6, u32_at(header, 42))
            }
        };
        let header = record.get(..length)?;
        let name_len = usize::from(u16_at(header, shared + 22));
        let name = record.get(length..length + name_len)?;
        Entry::from_shared(&header[shared..], name, offset).ok()
    }
}

fn next(file: &[u8], from: usize) -> Option<Found> {
    file.get(from..)?
        .windows(LOCAL_SIGNATURE.len())
        .position(|window| window == LOCAL_SIGNATURE || window == CENTRAL_SIGNATURE)
        .map(|distance| {
            let at = from + distance;
            Found {
                at,
                kind: match file[at..].starts_with(&LOCAL_SIGNATURE) {
                    true => Kind::Local,
                    false => Kind::Central,
                },
            }
        })
}

fn recover(file: &[u8], entry: &Entry) -> Option<Vec<u8>> {
    let packed = file.get(entry.data_offset() as usize..entry.end() as usize)?;
    unpack(entry, packed.to_vec()).ok()
}
