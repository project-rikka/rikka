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
pub struct AppId(String);

impl AppId {
    pub fn new(id: impl Into<String>) -> Result<AppId> {
        let id = id.into();
        let valid = !id.is_empty()
            && id.len() <= MAX_LENGTH
            && id.bytes().all(|byte| ALPHABET.contains(&byte));
        if valid {
            Ok(AppId(id))
        } else {
            Err(Error::InvalidId(id))
        }
    }

    #[must_use]
    pub fn generate() -> AppId {
        let mut random = rand::rng();
        AppId(
            (0..GENERATED_LENGTH)
                .map(|_| char::from(ALPHABET[random.random_range(0..ALPHABET.len())]))
                .collect(),
        )
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for AppId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl FromStr for AppId {
    type Err = Error;

    fn from_str(id: &str) -> Result<AppId> {
        AppId::new(id)
    }
}

impl TryFrom<String> for AppId {
    type Error = Error;

    fn try_from(id: String) -> Result<AppId> {
        AppId::new(id)
    }
}

impl From<AppId> for String {
    fn from(id: AppId) -> String {
        id.0
    }
}
