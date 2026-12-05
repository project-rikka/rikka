use std::fmt;
use std::str::FromStr;

use rand::Rng as _;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";

const GENERATED_LENGTH: usize = 8;

const MAX_LENGTH: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct PrefixId(String);

impl PrefixId {
    pub fn new(id: impl Into<String>) -> Result<PrefixId> {
        let id = id.into();
        let valid = !id.is_empty()
            && id.len() <= MAX_LENGTH
            && id.bytes().all(|byte| ALPHABET.contains(&byte));
        if valid {
            Ok(PrefixId(id))
        } else {
            Err(Error::InvalidId(id))
        }
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub(crate) fn generate() -> PrefixId {
        let mut random = rand::rng();
        PrefixId(
            (0..GENERATED_LENGTH)
                .map(|_| char::from(ALPHABET[random.random_range(0..ALPHABET.len())]))
                .collect(),
        )
    }
}

impl fmt::Display for PrefixId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl TryFrom<String> for PrefixId {
    type Error = Error;

    fn try_from(id: String) -> Result<PrefixId> {
        PrefixId::new(id)
    }
}

impl From<PrefixId> for String {
    fn from(id: PrefixId) -> String {
        id.0
    }
}

impl FromStr for PrefixId {
    type Err = Error;

    fn from_str(id: &str) -> Result<PrefixId> {
        PrefixId::new(id)
    }
}
