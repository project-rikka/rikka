use serde::{Deserialize, Serialize};

use crate::api::item::CreateItemRequest;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AliasMailbox {
    #[serde(rename = "ID")]
    pub id: i64,
    #[serde(rename = "Email", default)]
    pub email: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AliasSuffix {
    pub suffix: String,
    pub signed_suffix: String,
    #[serde(rename = "IsCustom", default)]
    pub custom: bool,
    #[serde(rename = "IsPremium", default)]
    pub premium: bool,
    #[serde(default)]
    pub domain: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AliasOptions {
    #[serde(default)]
    pub suffixes: Vec<AliasSuffix>,
    #[serde(default)]
    pub mailboxes: Vec<AliasMailbox>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct AliasStats {
    #[serde(rename = "ForwardedEmails", default)]
    pub forwarded: i64,
    #[serde(rename = "RepliedEmails", default)]
    pub replied: i64,
    #[serde(rename = "BlockedEmails", default)]
    pub blocked: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AliasDetails {
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub modify: bool,
    #[serde(default)]
    pub mailboxes: Vec<AliasMailbox>,
    #[serde(default)]
    pub available_mailboxes: Vec<AliasMailbox>,
    #[serde(default)]
    pub stats: Option<AliasStats>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default)]
    pub display_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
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
