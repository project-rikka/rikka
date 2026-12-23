use std::fs::File;
use std::io::{self, BufWriter};
use std::path::{Path, PathBuf};

use rikka_fs::Replace;

use super::encode::Encoded;
use super::read::Reader;
use crate::digest::Digest;
use crate::document::Document;
use crate::error::{Error, Result};

/// A document together with the fingerprint of the file it came from.
#[derive(Clone, Debug)]
pub struct Loaded {
    pub document: Document,
    pub fingerprint: Digest,
}

/// What a save may replace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overwrite {
    /// The path must be free.
    Never,
    /// The file must still be the one that was opened.
    Unchanged(Digest),
    /// Whatever is there goes.
    Anything,
}

impl Document {
    pub fn load(path: impl AsRef<Path>) -> Result<Loaded> {
        Reader::open(path)?.read()
    }

    /// Reads a document from the bytes of a file.
    pub fn from_bytes(bytes: &[u8]) -> Result<Loaded> {
        Reader::from_source(bytes)?.read()
    }

    /// The bytes of the file this document is saved as.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        self.require_valid()?;
        Encoded::new(self)?.write(Vec::new())
    }

    /// The hash that is equal exactly when two documents are.
    pub fn fingerprint(&self) -> Result<Digest> {
        Ok(Encoded::new(self)?.fingerprint())
    }

    /// Writes a file beside the target, reads it back, and only then replaces the target.
    pub fn save(&self, path: impl AsRef<Path>, overwrite: Overwrite) -> Result<Digest> {
        let path = path.as_ref();
        self.require_valid()?;
        let encoded = Encoded::new(self)?;
        let failed = |source: io::Error| Error::Write {
            path: path.to_path_buf(),
            source,
        };
        let staged = Replace::new(path).stage().map_err(failed)?;
        let staged = encoded
            .write(BufWriter::new(staged))?
            .into_inner()
            .map_err(|error| failed(error.into_error()))?;
        let expected = encoded.fingerprint();
        let actual = Reader::open(staged.path())?.verify()?;
        if actual != expected {
            return Err(Error::Unfaithful {
                path: path.to_path_buf(),
                expected,
                actual,
            });
        }
        match overwrite {
            Overwrite::Never => {
                let target: PathBuf = staged.target().to_path_buf();
                staged
                    .commit_unused(std::iter::once(target))
                    .map_err(failed)?;
            }
            Overwrite::Unchanged(opened) => {
                let current = Reader::open(path).map(|reader: Reader<File>| reader.fingerprint());
                if current.ok() != Some(opened) {
                    return Err(Error::Changed {
                        path: path.to_path_buf(),
                    });
                }
                staged.commit().map_err(failed)?;
            }
            Overwrite::Anything => staged.commit().map_err(failed)?,
        }
        Ok(expected)
    }
}
