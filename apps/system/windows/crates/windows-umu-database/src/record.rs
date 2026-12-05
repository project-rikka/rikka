use std::fmt;
use std::str::FromStr;

use crate::error::Error;
use crate::store::Store;

const UMU_PREFIX: &str = "umu-";

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct UmuId(String);

impl UmuId {
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    #[must_use]
    pub fn steam_app_id(&self) -> Option<u32> {
        self.0[UMU_PREFIX.len()..].parse().ok()
    }
}

impl FromStr for UmuId {
    type Err = Error;

    fn from_str(text: &str) -> Result<UmuId, Error> {
        let text = text.trim();
        let valid = text.len() > UMU_PREFIX.len()
            && text.is_char_boundary(UMU_PREFIX.len())
            && text[..UMU_PREFIX.len()].eq_ignore_ascii_case(UMU_PREFIX)
            && !text.contains(char::is_whitespace);
        match valid {
            true => Ok(UmuId(format!("{UMU_PREFIX}{}", &text[UMU_PREFIX.len()..]))),
            false => Err(Error::InvalidUmuId(text.to_owned())),
        }
    }
}

impl fmt::Display for UmuId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub title: String,
    pub store: Store,
    pub codename: Option<String>,
    pub umu_id: UmuId,
    pub acronym: Option<String>,
    pub notes: Option<String>,
    pub executable: Option<String>,
}

impl Record {
    #[must_use]
    pub fn executable_name(&self) -> Option<&str> {
        self.executable.as_deref().map(file_name)
    }
}

pub(crate) fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}
