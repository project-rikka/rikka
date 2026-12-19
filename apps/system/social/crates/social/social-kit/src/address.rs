use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Address {
    pub account: Option<String>,
    pub url: String,
}

impl Address {
    #[must_use]
    pub fn new(account: Option<String>, url: impl Into<String>) -> Address {
        Address {
            account,
            url: url.into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Opening {
    Account(Option<String>),
    Address(Address),
    Thread { account: String, id: String },
    SignIn,
}
