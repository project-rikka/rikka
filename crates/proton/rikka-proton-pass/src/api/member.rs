use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::api::{ShareRole, ShareTarget};
use crate::identifier::ShareId;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ShareMember {
    #[serde(rename = "ShareID")]
    pub share_id: ShareId,
    #[serde(default)]
    pub user_name: String,
    #[serde(default)]
    pub user_email: String,
    #[serde(default)]
    pub owner: Option<bool>,
    #[serde(rename = "TargetType", default)]
    pub target: ShareTarget,
    #[serde(rename = "TargetID", default)]
    pub target_id: String,
    #[serde(default)]
    pub permission: i64,
    #[serde(rename = "ShareRoleID", default)]
    pub role_id: Option<String>,
    #[serde(rename = "IsGroupShare", default)]
    pub group_share: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "rikka_proton_api::unix_seconds::optional"
    )]
    pub expire_time: Option<Timestamp>,
    #[serde(default, with = "rikka_proton_api::unix_seconds")]
    pub create_time: Timestamp,
}

impl ShareMember {
    #[must_use]
    pub fn is_owner(&self) -> bool {
        self.owner.unwrap_or_default()
    }

    #[must_use]
    pub fn role(&self) -> ShareRole {
        ShareRole::from_role_id(self.role_id.as_deref().unwrap_or_default(), self.is_owner())
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct MembersEnvelope {
    #[serde(default)]
    pub(crate) shares: Vec<ShareMember>,
    #[serde(default)]
    pub(crate) last_token: Option<String>,
}
