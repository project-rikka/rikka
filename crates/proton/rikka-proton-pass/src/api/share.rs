use jiff::Timestamp;
use rikka_proton_account::AddressId;
use rikka_proton_api::wire_enum;
use serde::{Deserialize, Serialize};

use crate::identifier::{FolderId, GroupId, ItemId, ShareId, VaultId};

wire_enum! {
    pub enum ShareTarget: default Vault {
        Vault = 1,
        Item = 2,
        Folder = 3,
    }
}

impl ShareTarget {
    #[must_use]
    pub fn item_id(self, target_id: &str) -> Option<ItemId> {
        (self == ShareTarget::Item).then(|| ItemId::from(target_id))
    }

    #[must_use]
    pub fn folder_id(self, target_id: &str) -> Option<FolderId> {
        (self == ShareTarget::Folder).then(|| FolderId::from(target_id))
    }

    #[must_use]
    pub fn as_str(&self) -> &'static str {
        match self {
            ShareTarget::Vault => "vault",
            ShareTarget::Item => "item",
            ShareTarget::Folder => "folder",
            ShareTarget::Other(_) => "unknown",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShareRole {
    Owner,
    Manager,
    Editor,
    Viewer,
    Other(String),
}

impl ShareRole {
    pub(crate) fn from_role_id(role_id: &str, is_owner: bool) -> ShareRole {
        if is_owner {
            return ShareRole::Owner;
        }

        match role_id {
            "1" => ShareRole::Manager,
            "2" => ShareRole::Editor,
            "3" => ShareRole::Viewer,
            other => ShareRole::Other(other.to_owned()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MemberRole {
    Manager,
    Editor,
    Viewer,
}

impl MemberRole {
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            MemberRole::Manager => "1",
            MemberRole::Editor => "2",
            MemberRole::Viewer => "3",
        }
    }
}

impl From<MemberRole> for ShareRole {
    fn from(role: MemberRole) -> ShareRole {
        match role {
            MemberRole::Manager => ShareRole::Manager,
            MemberRole::Editor => ShareRole::Editor,
            MemberRole::Viewer => ShareRole::Viewer,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ShareResponse {
    #[serde(rename = "ShareID")]
    pub share_id: ShareId,
    #[serde(rename = "VaultID", default)]
    pub vault_id: VaultId,
    #[serde(rename = "AddressID", default)]
    pub address_id: AddressId,
    #[serde(rename = "GroupID", default, skip_serializing_if = "Option::is_none")]
    pub group_id: Option<String>,
    #[serde(rename = "TargetType", default)]
    pub target: ShareTarget,
    #[serde(rename = "TargetID", default)]
    pub target_id: String,
    #[serde(default)]
    pub permission: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_key_rotation: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_format_version: Option<i32>,
    #[serde(rename = "ShareRoleID", default)]
    pub role_id: String,
    #[serde(default)]
    pub target_max_members: i64,
    #[serde(default)]
    pub target_members: i64,
    #[serde(default)]
    pub pending_invites: i64,
    #[serde(default)]
    pub new_user_invites_ready: i64,
    #[serde(default)]
    pub owner: bool,
    #[serde(default)]
    pub shared: bool,
    #[serde(rename = "CanAutoFill", default)]
    pub can_autofill: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "rikka_proton_api::unix_seconds::optional"
    )]
    pub expire_time: Option<Timestamp>,
    #[serde(default, with = "rikka_proton_api::unix_seconds")]
    pub create_time: Timestamp,
    #[serde(default)]
    pub flags: i64,
}

impl ShareResponse {
    #[must_use]
    pub fn group(&self) -> Option<GroupId> {
        self.group_id
            .as_deref()
            .filter(|group| !group.is_empty())
            .map(GroupId::from)
    }

    #[must_use]
    pub fn role(&self) -> ShareRole {
        ShareRole::from_role_id(&self.role_id, self.owner)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShareKeyResponse {
    #[serde(rename = "KeyRotation")]
    pub rotation: i64,
    #[serde(rename = "Key")]
    pub key: String,
    #[serde(rename = "UserKeyID", default, skip_serializing_if = "Option::is_none")]
    pub user_key_id: Option<String>,
    #[serde(
        rename = "CreateTime",
        default,
        with = "rikka_proton_api::unix_seconds"
    )]
    pub create_time: Timestamp,
}
