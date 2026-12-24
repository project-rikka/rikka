use std::borrow::Cow;
use std::collections::BTreeMap;

use rikka_deflate::{Deflater, Level};
use rikka_strict_zip::{Packed, Writer};

use super::encode::{Encoded, FORMAT};
use super::files::ModelFile;
use super::save::Loaded;
use super::{MEDIA_TYPE, layout};
use crate::digest::Digest;
use crate::document::Document;
use crate::error::{Error, Result};

/// The entries a document is saved as, for keeping many versions that share most of them.
#[derive(Clone, Debug)]
pub struct Pieces<'a> {
    pub fingerprint: Digest,
    /// The bytes of every entry and their hash, by path.
    pub entries: BTreeMap<String, (Digest, Cow<'a, [u8]>)>,
}

impl Document {
    /// Takes the document apart. It has to be valid, as for saving.
    pub fn pieces(&self) -> Result<Pieces<'_>> {
        self.require_valid()?;
        let encoded = Encoded::new(self)?;
        Ok(Pieces {
            fingerprint: encoded.fingerprint(),
            entries: encoded.into_pieces(),
        })
    }

    /// The hashes of the pieces a version consists of besides its first one, whose bytes are
    /// `model`.
    pub fn listed_pieces(model: &[u8]) -> Result<BTreeMap<String, Digest>> {
        Ok(FORMAT.decode::<ModelFile>(model)?.entries)
    }

    /// Puts a document together again. `piece` answers the bytes with a hash; the first one it is
    /// asked for has the fingerprint of the document.
    pub fn from_pieces<E: From<Error>>(
        fingerprint: Digest,
        mut piece: impl FnMut(&Digest) -> Result<Vec<u8>, E>,
    ) -> Result<Loaded, E> {
        let model = piece(&fingerprint)?;
        let mut entries = vec![(layout::MODEL.to_owned(), model)];
        for (path, digest) in Document::listed_pieces(&entries[0].1)? {
            entries.push((path, piece(&digest)?));
        }
        Ok(assembled(&entries)?)
    }
}

fn assembled(entries: &[(String, Vec<u8>)]) -> Result<Loaded> {
    let mut writer = Writer::new(Vec::new(), MEDIA_TYPE)?;
    let mut deflater = Deflater::new(Level::Fast);
    for (path, bytes) in entries {
        let packed = match layout::is_deflated(path) {
            true => Packed::deflated(bytes, &mut deflater),
            false => Packed::stored(bytes),
        };
        writer.add(path, &packed)?;
    }
    Document::from_bytes(&writer.finish()?)
}
