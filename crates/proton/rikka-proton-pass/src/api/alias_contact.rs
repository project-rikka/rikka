use jiff::Timestamp;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AliasContact {
    #[serde(rename = "ID")]
    id: i64,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    blocked: bool,
    #[serde(default)]
    reverse_alias: String,
    #[serde(default)]
    email: String,
    #[serde(default, with = "rikka_proton_api::unix_seconds")]
    create_time: Timestamp,
    #[serde(rename = "RepliedEmails", default)]
    replied: i64,
    #[serde(rename = "ForwardedEmails", default)]
    forwarded: i64,
    #[serde(default)]
    blocked_emails: i64,
}

impl AliasContact {
    #[must_use]
    pub fn id(&self) -> i64 {
        self.id
    }

    #[must_use]
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    #[must_use]
    pub fn reverse_alias(&self) -> &str {
        &self.reverse_alias
    }

    #[must_use]
    pub fn email(&self) -> &str {
        &self.email
    }

    #[must_use]
    pub fn create_time(&self) -> Timestamp {
        self.create_time
    }

    #[must_use]
    pub fn blocked_emails(&self) -> i64 {
        self.blocked_emails
    }
}
