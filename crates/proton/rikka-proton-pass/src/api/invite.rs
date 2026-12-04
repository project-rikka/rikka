use jiff::Timestamp;
use rikka_proton_account::AddressId;
use rikka_proton_api::wire_enum;
use serde::{Deserialize, Serialize};

use crate::api::ShareTarget;
use crate::identifier::{InviteId, InviteToken, ItemId, NewUserInviteId};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InviteKey {
    #[serde(rename = "KeyRotation")]
    pub rotation: i64,
    #[serde(rename = "Key")]
    pub key: String,
}

impl InviteKey {
    pub(crate) fn new(rotation: i64, key: String) -> InviteKey {
        InviteKey { rotation, key }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct InviteVaultData {
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub content_key_rotation: i64,
    #[serde(default)]
    pub content_format_version: i32,
    #[serde(default)]
    pub member_count: i64,
    #[serde(default)]
    pub item_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct UserInviteResponse {
    #[serde(rename = "InviteToken")]
    pub token: InviteToken,
    #[serde(default)]
    pub reminders_sent: i64,
    #[serde(rename = "TargetType", default)]
    pub target: ShareTarget,
    #[serde(rename = "TargetID", default)]
    pub target_id: String,
    #[serde(default)]
    pub inviter_email: String,
    #[serde(default)]
    pub invited_email: String,
    #[serde(rename = "InvitedAddressID", default)]
    pub invited_address_id: AddressId,
    #[serde(default)]
    pub keys: Vec<InviteKey>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vault_data: Option<InviteVaultData>,
    #[serde(default)]
    pub from_new_user: bool,
    #[serde(default, with = "rikka_proton_api::unix_seconds")]
    pub create_time: Timestamp,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ShareInvite {
    #[serde(rename = "InviteID")]
    pub id: InviteId,
    #[serde(default)]
    pub invited_email: String,
    #[serde(default)]
    pub inviter_email: String,
    #[serde(rename = "ShareRoleID", default)]
    pub role_id: String,
    #[serde(rename = "TargetType", default)]
    pub target: ShareTarget,
    #[serde(rename = "TargetID", default)]
    pub target_id: String,
    #[serde(default)]
    pub reminders_sent: i64,
    #[serde(default, with = "rikka_proton_api::unix_seconds")]
    pub create_time: Timestamp,
    #[serde(default, with = "rikka_proton_api::unix_seconds")]
    pub modify_time: Timestamp,
}

wire_enum! {
    pub enum NewUserInviteState: default WaitingForAccount {
        WaitingForAccount = 1,
        Ready = 2,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct NewUserInvite {
    #[serde(rename = "NewUserInviteID")]
    pub id: NewUserInviteId,
    #[serde(default)]
    pub state: NewUserInviteState,
    #[serde(rename = "TargetType", default)]
    pub target: ShareTarget,
    #[serde(rename = "TargetID", default)]
    pub target_id: String,
    #[serde(rename = "ShareRoleID", default)]
    pub role_id: String,
    #[serde(default)]
    pub invited_email: String,
    #[serde(default)]
    pub inviter_email: String,
    #[serde(default)]
    pub signature: String,
    #[serde(default, with = "rikka_proton_api::unix_seconds")]
    pub create_time: Timestamp,
    #[serde(default, with = "rikka_proton_api::unix_seconds")]
    pub modify_time: Timestamp,
}

impl NewUserInvite {
    #[must_use]
    pub fn is_ready(&self) -> bool {
        self.state == NewUserInviteState::Ready
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ShareInvites {
    #[serde(default)]
    pub invites: Vec<ShareInvite>,
    #[serde(default)]
    pub new_user_invites: Vec<NewUserInvite>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct InviteSuggestion {
    #[serde(rename = "Email", default)]
    pub email: String,
    #[serde(rename = "AddressID", default)]
    pub address_id: Option<AddressId>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OrganizationRecommendation {
    #[serde(rename = "Email", default)]
    pub email: String,
    #[serde(rename = "AlreadyHasAccess", default)]
    pub has_access: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct OrganizationRecommendations {
    #[serde(default)]
    pub group_display_name: Option<String>,
    #[serde(default)]
    pub next_token: Option<String>,
    #[serde(default)]
    pub entries: Vec<OrganizationRecommendation>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct CreateInviteRequest {
    #[serde(rename = "Keys")]
    pub(crate) keys: Vec<InviteKey>,
    #[serde(rename = "Email")]
    pub(crate) email: String,
    #[serde(rename = "TargetType")]
    pub(crate) target: ShareTarget,
    #[serde(rename = "ShareRoleID")]
    pub(crate) role_id: &'static str,
    #[serde(rename = "ItemID", skip_serializing_if = "Option::is_none")]
    pub(crate) item_id: Option<ItemId>,
    #[serde(
        rename = "ExpirationTime",
        skip_serializing_if = "Option::is_none",
        with = "rikka_proton_api::unix_seconds::optional"
    )]
    pub(crate) expiration_time: Option<Timestamp>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct CreateNewUserInviteRequest {
    #[serde(rename = "Email")]
    pub(crate) email: String,
    #[serde(rename = "TargetType")]
    pub(crate) target: ShareTarget,
    #[serde(rename = "Signature")]
    pub(crate) signature: String,
    #[serde(rename = "ShareRoleID")]
    pub(crate) role_id: &'static str,
    #[serde(rename = "ItemID", skip_serializing_if = "Option::is_none")]
    pub(crate) item_id: Option<ItemId>,
    #[serde(
        rename = "ExpirationTime",
        skip_serializing_if = "Option::is_none",
        with = "rikka_proton_api::unix_seconds::optional"
    )]
    pub(crate) expiration_time: Option<Timestamp>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct InviteKeysRequest {
    #[serde(rename = "Keys")]
    pub(crate) keys: Vec<InviteKey>,
}
