use crate::error::Error;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trouble {
    reason: String,
}

impl Trouble {
    #[must_use]
    pub fn new(reason: impl Into<String>) -> Trouble {
        Trouble {
            reason: reason.into(),
        }
    }

    #[must_use]
    pub fn reason(&self) -> &str {
        &self.reason
    }
}

impl From<&Error> for Trouble {
    fn from(error: &Error) -> Trouble {
        Trouble::new(error.to_string())
    }
}
