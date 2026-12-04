use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::identifier::{ContactEmailId, ContactId, GroupId};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ContactEmail {
    #[serde(rename = "ID", default)]
    pub id: ContactEmailId,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub name: String,
    #[serde(rename = "Type", default)]
    pub types: Vec<String>,
    #[serde(default, with = "rikka_proton_api::flag")]
    pub defaults: bool,
    #[serde(default)]
    pub order: i32,
    #[serde(rename = "ContactID", default)]
    pub contact_id: ContactId,
    #[serde(rename = "LabelIDs", default)]
    pub groups: Vec<GroupId>,
    #[serde(default, with = "rikka_proton_api::unix_seconds")]
    pub last_used_time: Timestamp,
}
