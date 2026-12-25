use std::fmt;

use rikka_secrets::{Entry, Secrets, schema};

use crate::error::{Error, Result};

const SERVICE: &str = "service";
const BRAVE: &str = "brave";
const LABEL: &str = "Brave Search API key";

/// The person's Brave Search API key, which lives in the keyring.
#[derive(Clone, PartialEq, Eq)]
pub struct SearchKey(String);

impl SearchKey {
    /// The key in `typed`, unless it is blank.
    #[must_use]
    pub fn new(typed: &str) -> Option<SearchKey> {
        let typed = typed.trim();
        (!typed.is_empty()).then(|| SearchKey(typed.to_owned()))
    }

    /// Whether a key is kept, without asking the person to unlock a locked keyring.
    pub async fn is_kept() -> Result<bool> {
        Ok(Secrets::shared().await?.contains(&entry()).await?)
    }

    /// Reads the kept key, asking the person to unlock a locked keyring.
    pub async fn kept() -> Result<SearchKey> {
        let found = Secrets::unlocked().await?.lookup(&entry()).await?;
        found
            .and_then(|secret| SearchKey::new(&String::from_utf8_lossy(secret.expose())))
            .ok_or(Error::Keyless)
    }

    pub async fn keep(&self) -> Result<()> {
        let secrets = Secrets::unlocked().await?;
        secrets.store(&entry(), LABEL, self.0.as_bytes()).await?;
        Ok(())
    }

    pub async fn forget() -> Result<()> {
        Secrets::unlocked().await?.remove(&entry()).await?;
        Ok(())
    }

    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SearchKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("SearchKey").finish_non_exhaustive()
    }
}

fn entry() -> Entry {
    Entry::new(schema::WEB_SEARCH).attribute(SERVICE, BRAVE)
}
