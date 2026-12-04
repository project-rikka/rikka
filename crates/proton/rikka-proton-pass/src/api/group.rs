use jiff::Timestamp;
use rikka_proton_account::{AddressId, AddressKey};
use serde::{Deserialize, Serialize};

use crate::api::{InviteKey, InviteVaultData, ShareTarget};
use crate::identifier::{GroupId, InviteId, InviteToken};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct GroupAddress {
    #[serde(rename = "ID")]
    pub id: AddressId,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub keys: Vec<AddressKey>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Group {
    #[serde(rename = "ID")]
    pub id: GroupId,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub address: Option<GroupAddress>,
    #[serde(default)]
    pub permissions: i64,
    #[serde(default, with = "rikka_proton_api::unix_seconds")]
    pub create_time: Timestamp,
    #[serde(default)]
    pub flags: i64,
    #[serde(default)]
    pub group_visibility: i64,
    #[serde(default)]
    pub member_visibility: i64,
    #[serde(default)]
    pub description: Option<String>,
}

impl Group {
    #[must_use]
    pub fn email(&self) -> Option<&str> {
        self.address.as_ref().map(|address| address.email.as_str())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupMember {
    #[serde(rename = "ID")]
    pub id: String,
    #[serde(rename = "Type", default)]
    pub kind: i64,
    #[serde(rename = "State", default)]
    pub state: i64,
    #[serde(
        rename = "CreateTime",
        default,
        with = "rikka_proton_api::unix_seconds"
    )]
    pub create_time: Timestamp,
    #[serde(rename = "GroupID")]
    pub group_id: GroupId,
    #[serde(rename = "AddressID", default)]
    pub address_id: Option<AddressId>,
    #[serde(rename = "Email", default)]
    pub email: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupInviteResponse {
    #[serde(rename = "InviteID")]
    pub id: InviteId,
    #[serde(rename = "InviterUserID", default)]
    pub inviter_user_id: String,
    #[serde(rename = "InviterEmail", default)]
    pub inviter_email: String,
    #[serde(rename = "InvitedGroupID")]
    pub group_id: GroupId,
    #[serde(rename = "InvitedEmail", default)]
    pub invited_email: String,
    #[serde(rename = "TargetType", default)]
    pub target: ShareTarget,
    #[serde(rename = "TargetID", default)]
    pub target_id: String,
    #[serde(rename = "RemindersSent", default)]
    pub reminders_sent: i64,
    #[serde(rename = "InviteToken")]
    pub token: InviteToken,
    #[serde(rename = "InvitedAddressID", default)]
    pub invited_address_id: AddressId,
    #[serde(rename = "Keys", default)]
    pub keys: Vec<InviteKey>,
    #[serde(rename = "VaultData", default, skip_serializing_if = "Option::is_none")]
    pub vault_data: Option<InviteVaultData>,
    #[serde(rename = "IsGroupOwner", default)]
    pub group_owner: bool,
    #[serde(
        rename = "CreateTime",
        default,
        with = "rikka_proton_api::unix_seconds"
    )]
    pub create_time: Timestamp,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct GroupInvitePage {
    #[serde(rename = "Invites", default)]
    pub(crate) invites: Vec<GroupInviteResponse>,
    #[serde(rename = "LastID", default)]
    pub(crate) last_id: Option<String>,
}
