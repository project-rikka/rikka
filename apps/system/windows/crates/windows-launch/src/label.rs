use std::fmt;

use crate::error::{Error, Result};

const MAX_LENGTH: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Label(String);

impl Label {
    pub fn new(label: impl Into<String>) -> Result<Label> {
        let label = label.into();
        let valid = !label.is_empty()
            && label.len() <= MAX_LENGTH
            && !label.starts_with('.')
            && label
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'));
        match valid {
            true => Ok(Label(label)),
            false => Err(Error::InvalidLabel(label)),
        }
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Label {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}
