use std::io::{self, Read};

use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

const CHUNK_BYTES: usize = 64 * 1024;

macro_rules! hexadecimal {
    ($(#[$doc:meta])* $name:ident, $bytes:literal) => {
        $(#[$doc])*
        #[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub struct $name(pub [u8; $bytes]);

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
            }
        }

        impl std::fmt::Debug for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "{self}")
            }
        }

        impl From<$name> for String {
            fn from(value: $name) -> String {
                value.to_string()
            }
        }

        impl TryFrom<String> for $name {
            type Error = InvalidHexadecimal;

            fn try_from(text: String) -> Result<$name, InvalidHexadecimal> {
                let mut bytes = [0; $bytes];
                match decode(&text, &mut bytes) {
                    true => Ok($name(bytes)),
                    false => Err(InvalidHexadecimal(text)),
                }
            }
        }
    };
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("\"{0}\" is not lowercase hexadecimal of the right length")]
pub struct InvalidHexadecimal(pub String);

fn decode(text: &str, into: &mut [u8]) -> bool {
    let digit = |byte: u8| match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    };
    let (pairs, _) = text.as_bytes().as_chunks::<2>();
    text.len() == into.len() * 2
        && pairs
            .iter()
            .zip(into)
            .all(|([high, low], byte)| match (digit(*high), digit(*low)) {
                (Some(high), Some(low)) => {
                    *byte = high << 4 | low;
                    true
                }
                _ => false,
            })
}

hexadecimal!(Digest, 32);

hexadecimal!(ModelId, 16);

hexadecimal!(Lineage, 16);

impl Digest {
    #[must_use]
    pub fn from_bytes(bytes: &[u8]) -> Digest {
        Digest(Sha256::digest(bytes).into())
    }

    /// Hashes everything a reader gives, without holding it in memory.
    pub fn from_reader(mut reader: impl Read) -> io::Result<Digest> {
        let mut hash = Sha256::new();
        let mut chunk = vec![0; CHUNK_BYTES];
        loop {
            match reader.read(&mut chunk) {
                Ok(0) => return Ok(Digest(hash.finalize().into())),
                Ok(count) => hash.update(&chunk[..count]),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => return Err(error),
            }
        }
    }
}

/// Hashes several values so that their boundaries count.
#[derive(Clone, Debug, Default)]
pub struct Hasher(Sha256);

impl Hasher {
    #[must_use]
    pub fn new() -> Hasher {
        Hasher::default()
    }

    #[must_use]
    pub fn field(mut self, bytes: &[u8]) -> Hasher {
        self.0.update((bytes.len() as u64).to_le_bytes());
        self.0.update(bytes);
        self
    }

    #[must_use]
    pub fn finish(self) -> Digest {
        Digest(self.0.finalize().into())
    }

    fn finish_short(self) -> [u8; 16] {
        let Digest(long) = self.finish();
        std::array::from_fn(|index| long[index])
    }
}

fn random() -> Result<[u8; 16], getrandom::Error> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes)?;
    Ok(bytes)
}

impl ModelId {
    /// A new id for a model made from nothing.
    pub fn random() -> Result<ModelId, getrandom::Error> {
        random().map(ModelId)
    }

    /// The same id whenever the same source is converted.
    #[must_use]
    pub fn derived(source: Hasher) -> ModelId {
        ModelId(source.field(b"model").finish_short())
    }
}

impl Lineage {
    /// A new family, for a mesh made from nothing or rebuilt.
    pub fn random() -> Result<Lineage, getrandom::Error> {
        random().map(Lineage)
    }

    /// The same family whenever the same source is converted.
    #[must_use]
    pub fn derived(source: Hasher) -> Lineage {
        Lineage(source.field(b"lineage").finish_short())
    }
}
