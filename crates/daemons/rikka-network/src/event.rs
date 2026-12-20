use std::fmt;

use rikka_types::Redacted;

use crate::request::Action;
use crate::snapshot::Snapshot;

#[derive(Clone, Default)]
pub struct Secrets {
    pub passphrase: Option<String>,
    pub password: Option<String>,
    pub private_key_password: Option<String>,
}

impl fmt::Debug for Secrets {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Secrets")
            .field("passphrase", &Redacted::option(self.passphrase.as_ref()))
            .field("password", &Redacted::option(self.password.as_ref()))
            .field(
                "private_key_password",
                &Redacted::option(self.private_key_password.as_ref()),
            )
            .finish()
    }
}

impl Secrets {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.passphrase.is_none() && self.password.is_none() && self.private_key_password.is_none()
    }
}

#[derive(Clone, Debug)]
pub enum Event {
    Changed(Box<Snapshot>),
    Answered {
        action: Action,
        error: Option<String>,
    },
    Revealed {
        uuid: String,
        secrets: Secrets,
    },
}
