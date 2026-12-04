use jiff::Timestamp;
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::identifier::{KeyId, UserId};
use crate::user_key::UserKey;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct User {
    #[serde(rename = "ID")]
    pub id: UserId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(default)]
    pub keys: Vec<UserKey>,
    #[serde(default)]
    pub used_space: u64,
    #[serde(default)]
    pub max_space: u64,
    #[serde(default)]
    pub max_upload: u64,
    #[serde(default, with = "rikka_proton_api::unix_seconds")]
    pub create_time: Timestamp,
    #[serde(default)]
    pub credit: i64,
    #[serde(default)]
    pub currency: String,
    #[serde(rename = "Type", default)]
    pub kind: i32,
    #[serde(default)]
    pub role: i32,
    #[serde(default, with = "rikka_proton_api::flag")]
    pub private: bool,
    #[serde(default)]
    pub subscribed: i32,
    #[serde(default)]
    pub services: i32,
    #[serde(default)]
    pub delinquent: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flags: Option<BTreeMap<String, bool>>,
}

impl User {
    #[must_use]
    pub fn key(&self, id: &KeyId) -> Option<&UserKey> {
        self.keys.iter().find(|key| key.id() == id)
    }

    #[must_use]
    pub fn primary_key(&self) -> Option<&UserKey> {
        self.keys
            .iter()
            .find(|key| key.is_primary())
            .or_else(|| self.keys.first())
    }

    #[must_use]
    pub fn flag(&self, name: &str) -> Option<bool> {
        self.flags
            .as_ref()
            .and_then(|flags| flags.get(name))
            .copied()
    }
}
