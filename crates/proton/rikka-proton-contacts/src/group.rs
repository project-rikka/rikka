use serde::{Deserialize, Serialize};

use crate::identifier::GroupId;

pub(crate) const CONTACT_GROUP: i32 = 2;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ContactGroup {
    #[serde(rename = "ID", default)]
    pub id: GroupId,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub color: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub order: i32,
    #[serde(default, with = "rikka_proton_api::flag")]
    pub display: bool,
    #[serde(default, with = "rikka_proton_api::flag")]
    pub notify: bool,
    #[serde(rename = "Type", default)]
    pub kind: i32,
}

impl ContactGroup {
    #[must_use]
    pub fn is_contact_group(&self) -> bool {
        self.kind == CONTACT_GROUP
    }
}
