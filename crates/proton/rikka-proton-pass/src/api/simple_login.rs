use serde::{Deserialize, Serialize};

use crate::identifier::PendingAliasId;

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AliasSyncStatus {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub pending_alias_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingAlias {
    #[serde(rename = "PendingAliasID")]
    pub id: PendingAliasId,
    #[serde(rename = "AliasEmail", default)]
    pub email: String,
    #[serde(rename = "AliasNote", default)]
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AliasDomain {
    #[serde(rename = "Domain", default)]
    pub domain: String,
    #[serde(rename = "IsCustom", default)]
    pub custom: bool,
    #[serde(rename = "IsPremium", default)]
    pub premium: bool,
    #[serde(rename = "MXVerified", default)]
    pub mx_verified: bool,
    #[serde(rename = "IsDefault", default)]
    pub default: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AliasSettings {
    #[serde(rename = "DefaultAliasDomain", default)]
    pub default_alias_domain: Option<String>,
    #[serde(rename = "DefaultMailboxID", default)]
    pub default_mailbox_id: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct UserMailbox {
    #[serde(rename = "MailboxID")]
    pub id: i64,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub pending_email: Option<String>,
    #[serde(default)]
    pub verified: bool,
    #[serde(rename = "IsDefault", default)]
    pub default: bool,
    #[serde(default)]
    pub alias_count: i64,
    #[serde(rename = "CanBeEdited", default)]
    pub editable: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct PendingAliasPage {
    #[serde(default)]
    pub(crate) aliases: Vec<PendingAlias>,
    #[serde(default)]
    pub(crate) last_token: Option<String>,
}
