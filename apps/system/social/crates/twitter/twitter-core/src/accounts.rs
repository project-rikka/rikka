use std::path::Path;

use rikka_account_book::{FolderSecret, Record, Vault};
use rikka_secrets::schema;
use serde::{Deserialize, Serialize};

use crate::id::UserId;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub id: UserId,
    pub handle: String,
    pub name: String,
    pub avatar: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedAccount {
    pub key: String,
    pub account: Account,
}

impl Record for SavedAccount {
    const VAULT: Vault = Vault::new(schema::TWITTER);

    fn key(&self) -> &str {
        &self.key
    }

    fn is_same_account(&self, other: &SavedAccount) -> bool {
        self.account.id == other.account.id
    }
}

#[must_use]
pub fn account_secret(folder: &Path) -> FolderSecret {
    SavedAccount::VAULT.secret(folder).kind(SESSION_SECRET)
}

#[must_use]
pub fn chat_secret(folder: &Path) -> FolderSecret {
    SavedAccount::VAULT.secret(folder).kind(CHAT_SECRET)
}

const SESSION_SECRET: &str = "session";
const CHAT_SECRET: &str = "chat-keys";

#[derive(Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Cookies {
    entries: Vec<(String, String)>,
}

pub const AUTH_TOKEN: &str = "auth_token";
pub const CSRF_TOKEN: &str = "ct0";
pub const TWID: &str = "twid";

impl Cookies {
    #[must_use]
    pub fn new() -> Cookies {
        Cookies::default()
    }

    pub fn set(&mut self, name: impl Into<String>, value: impl Into<String>) {
        let name = name.into();
        let value = value.into();
        match self.entries.iter_mut().find(|(known, _)| *known == name) {
            Some(entry) => entry.1 = value,
            None => self.entries.push((name, value)),
        }
    }

    #[must_use]
    pub fn get(&self, name: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|(known, _)| known == name)
            .map(|(_, value)| value.as_str())
    }

    #[must_use]
    pub fn is_signed_in(&self) -> bool {
        self.get(AUTH_TOKEN).is_some_and(|token| !token.is_empty())
            && self.get(CSRF_TOKEN).is_some_and(|token| !token.is_empty())
            && self.user_id().is_some()
    }

    #[must_use]
    pub fn user_id(&self) -> Option<UserId> {
        let twid = self.get(TWID)?;
        let decoded = twid
            .replace("%3D", "=")
            .replace("%3d", "=")
            .replace('"', "");
        decoded
            .split('&')
            .find_map(|part| part.strip_prefix("u="))
            .and_then(|id| id.parse().ok())
    }

    #[must_use]
    pub fn header(&self) -> String {
        self.entries
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect::<Vec<_>>()
            .join("; ")
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(|(name, _)| name.as_str())
    }
}

impl std::fmt::Debug for Cookies {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Cookies")
            .field("names", &self.names().collect::<Vec<_>>())
            .finish()
    }
}
