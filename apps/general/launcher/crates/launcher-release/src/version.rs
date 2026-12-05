use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Version {
    major: u32,
    minor: u32,
    patch: u32,
}

#[derive(Debug, thiserror::Error)]
#[error("version {0:?} is not MAJOR.MINOR.PATCH")]
pub struct NotVersion(String);

impl FromStr for Version {
    type Err = NotVersion;

    fn from_str(text: &str) -> Result<Version, NotVersion> {
        let parts: Vec<&str> = text.split('.').collect();
        let [major, minor, patch] = parts.as_slice() else {
            return Err(NotVersion(text.to_owned()));
        };
        let number =
            |part: &str| match !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()) {
                true => part.parse::<u32>().map_err(|_| NotVersion(text.to_owned())),
                false => Err(NotVersion(text.to_owned())),
            };
        Ok(Version {
            major: number(major)?,
            minor: number(minor)?,
            patch: number(patch)?,
        })
    }
}

impl TryFrom<String> for Version {
    type Error = NotVersion;

    fn try_from(text: String) -> Result<Version, NotVersion> {
        text.parse()
    }
}

impl From<Version> for String {
    fn from(version: Version) -> String {
        version.to_string()
    }
}

impl fmt::Display for Version {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}
