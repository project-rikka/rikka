use serde::{Deserialize, Serialize};

use crate::api::item::CreateItemRequest;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AliasMailbox {
    #[serde(rename = "ID")]
    id: i64,
    #[serde(rename = "Email", default)]
    email: String,
}

impl AliasMailbox {
    #[must_use]
    pub fn id(&self) -> i64 {
        self.id
    }

    #[must_use]
    pub fn email(&self) -> &str {
        &self.email
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AliasSuffix {
    suffix: String,
    signed_suffix: String,
    #[serde(rename = "IsCustom", default)]
    custom: bool,
    #[serde(rename = "IsPremium", default)]
    premium: bool,
    #[serde(default)]
    domain: String,
}

impl AliasSuffix {
    #[must_use]
    pub fn suffix(&self) -> &str {
        &self.suffix
    }

    #[must_use]
    pub fn signed_suffix(&self) -> &str {
        &self.signed_suffix
    }

    #[must_use]
    pub fn domain(&self) -> &str {
        &self.domain
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AliasOptions {
    #[serde(default)]
    suffixes: Vec<AliasSuffix>,
    #[serde(default)]
    mailboxes: Vec<AliasMailbox>,
}

impl AliasOptions {
    #[must_use]
    pub fn suffixes(&self) -> &[AliasSuffix] {
        &self.suffixes
    }

    #[must_use]
    pub fn mailboxes(&self) -> &[AliasMailbox] {
        &self.mailboxes
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct AliasStats {
    #[serde(rename = "ForwardedEmails", default)]
    forwarded: i64,
    #[serde(rename = "RepliedEmails", default)]
    replied: i64,
    #[serde(rename = "BlockedEmails", default)]
    blocked: i64,
}

impl AliasStats {
    #[must_use]
    pub fn forwarded(&self) -> i64 {
        self.forwarded
    }

    #[must_use]
    pub fn replied(&self) -> i64 {
        self.replied
    }

    #[must_use]
    pub fn blocked(&self) -> i64 {
        self.blocked
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AliasDetails {
    #[serde(default)]
    email: String,
    #[serde(default)]
    modify: bool,
    #[serde(default)]
    mailboxes: Vec<AliasMailbox>,
    #[serde(default)]
    available_mailboxes: Vec<AliasMailbox>,
    #[serde(default)]
    stats: Option<AliasStats>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(default)]
    display_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    note: Option<String>,
}

impl AliasDetails {
    #[must_use]
    pub fn email(&self) -> &str {
        &self.email
    }

    #[must_use]
    pub fn mailboxes(&self) -> &[AliasMailbox] {
        &self.mailboxes
    }

    #[must_use]
    pub fn available_mailboxes(&self) -> &[AliasMailbox] {
        &self.available_mailboxes
    }

    #[must_use]
    pub fn stats(&self) -> Option<AliasStats> {
        self.stats
    }

    #[must_use]
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    #[must_use]
    pub fn display_name(&self) -> &str {
        &self.display_name
    }

    #[must_use]
    pub fn note(&self) -> Option<&str> {
        self.note.as_deref()
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct CreateAliasRequest {
    pub(crate) prefix: String,
    pub(crate) signed_suffix: String,
    #[serde(rename = "MailboxIDs")]
    pub(crate) mailbox_ids: Vec<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) alias_name: Option<String>,
    pub(crate) item: CreateItemRequest,
}
