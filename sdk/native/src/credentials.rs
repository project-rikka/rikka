use std::sync::Arc;

use rikka_secrets::blocking::Secrets;
use rikka_secrets::{Entry, Error, schema};

use crate::error;
use crate::ffi;
use crate::values;

#[derive(Debug)]
pub(crate) struct Credentials {
    app: String,
    app_name: String,
}

#[derive(Debug, Default)]
pub(crate) struct Credential {
    secret: Option<String>,
    error_message: String,
}

#[derive(Debug, Default)]
pub(crate) struct CredentialNames {
    names: Vec<String>,
    error_message: String,
}

impl Credentials {
    pub(crate) fn new(app: String, app_name: String) -> Credentials {
        Credentials { app, app_name }
    }

    pub(crate) fn store(&self, name: &str, secret: &str) -> ffi::Status {
        let label = format!("{}: {name}", self.app_name);
        status(
            Secrets::unlocked()
                .and_then(|secrets| secrets.store(&self.entry(name), &label, secret.as_bytes())),
        )
    }

    pub(crate) fn lookup(&self, name: &str) -> Arc<Credential> {
        let found = Secrets::unlocked().and_then(|secrets| secrets.lookup(&self.entry(name)));
        Arc::new(match found {
            Ok(secret) => Credential {
                secret: secret.map(|secret| String::from_utf8_lossy(secret.expose()).into_owned()),
                error_message: String::new(),
            },
            Err(error) => Credential {
                secret: None,
                error_message: error.to_string(),
            },
        })
    }

    pub(crate) fn remove(&self, name: &str) -> ffi::Status {
        status(Secrets::unlocked().and_then(|secrets| secrets.remove(&self.entry(name)).map(drop)))
    }

    pub(crate) fn list(&self) -> Arc<CredentialNames> {
        let everything = Entry::new(schema::APP).attribute(schema::APP_ID, &self.app);
        let found = Secrets::unlocked().and_then(|secrets| secrets.search(&everything));
        Arc::new(match found {
            Ok(found) => {
                let mut names: Vec<String> = found
                    .into_iter()
                    .filter_map(|item| item.attributes.get(schema::APP_NAME).cloned())
                    .collect();
                names.sort();
                names.dedup();
                CredentialNames {
                    names,
                    error_message: String::new(),
                }
            }
            Err(error) => CredentialNames {
                names: Vec::new(),
                error_message: error.to_string(),
            },
        })
    }

    fn entry(&self, name: &str) -> Entry {
        Entry::new(schema::APP)
            .attribute(schema::APP_ID, &self.app)
            .attribute(schema::APP_NAME, name)
    }
}

impl Credential {
    pub(crate) fn is_found(&self) -> bool {
        self.secret.is_some()
    }

    pub(crate) fn secret(&self) -> &str {
        self.secret.as_deref().unwrap_or_default()
    }

    pub(crate) fn error_message(&self) -> &str {
        &self.error_message
    }
}

impl CredentialNames {
    pub(crate) fn count(&self) -> usize {
        self.names.len()
    }

    pub(crate) fn name(&self, index: usize) -> &str {
        values::indexed(&self.names, index, "credential name")
    }

    pub(crate) fn error_message(&self) -> &str {
        &self.error_message
    }
}

fn status(outcome: rikka_secrets::Result<()>) -> ffi::Status {
    match outcome {
        Ok(()) => ffi::Status::Ok,
        Err(error @ Error::Dismissed) => error::fail(ffi::Status::Cancelled, error),
        Err(error) => error::fail(ffi::Status::Failed, error),
    }
}
