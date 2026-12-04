use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::identifier::ShareId;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct PassPlan {
    #[serde(rename = "Type", default)]
    pub kind: String,
    #[serde(default)]
    pub internal_name: String,
    #[serde(default)]
    pub display_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vault_limit: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alias_limit: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub totp_limit: Option<i64>,
    #[serde(default)]
    pub hide_upgrade: bool,
    #[serde(
        default,
        with = "rikka_proton_api::unix_seconds::optional",
        skip_serializing_if = "Option::is_none"
    )]
    pub trial_end: Option<Timestamp>,
    #[serde(default)]
    pub manage_alias: bool,
    #[serde(default)]
    pub storage_allowed: bool,
    #[serde(default)]
    pub storage_used: i64,
    #[serde(default)]
    pub storage_quota: i64,
    #[serde(default)]
    pub storage_max_file_size: i64,
    #[serde(default)]
    pub folder_allowed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder_max_count: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder_max_children: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder_max_depth: Option<i64>,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct MonitorState {
    #[serde(rename = "ProtonAddress", default)]
    proton_addresses: bool,
    #[serde(rename = "Aliases", default)]
    aliases: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UserData {
    #[serde(
        rename = "DefaultShareID",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub default_share: Option<ShareId>,
    #[serde(rename = "AliasSyncEnabled", default)]
    pub alias_sync: bool,
    #[serde(rename = "PendingAliasToSync", default)]
    pub pending_aliases: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct UserAccess {
    pub plan: PassPlan,
    #[serde(default)]
    pub monitor: MonitorState,
    #[serde(default)]
    pub pending_invites: i64,
    #[serde(default)]
    pub waiting_new_user_invites: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_version_upgrade: Option<String>,
    #[serde(default)]
    pub user_data: UserData,
}
