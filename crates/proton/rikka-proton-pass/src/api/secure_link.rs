use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::identifier::{ItemId, SecureLinkId, ShareId};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct CreateSecureLinkRequest {
    pub(crate) revision: i64,
    pub(crate) expiration_time: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) max_read_count: Option<u32>,
    pub(crate) encrypted_item_key: String,
    pub(crate) encrypted_link_key: String,
    pub(crate) link_key_share_key_rotation: i64,
    pub(crate) link_key_encrypted_with_item_key: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct CreatedSecureLink {
    pub(crate) url: String,
    #[serde(rename = "PublicLinkID")]
    pub(crate) id: SecureLinkId,
    #[serde(default, with = "rikka_proton_api::unix_seconds")]
    pub(crate) expiration_time: Timestamp,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct SecureLinkResponse {
    #[serde(rename = "LinkID")]
    pub(crate) id: SecureLinkId,
    #[serde(default)]
    pub(crate) read_count: i64,
    #[serde(default)]
    pub(crate) max_read_count: Option<i64>,
    #[serde(default, with = "rikka_proton_api::unix_seconds")]
    pub(crate) expiration_time: Timestamp,
    #[serde(rename = "ShareID")]
    pub(crate) share_id: ShareId,
    #[serde(rename = "ItemID")]
    pub(crate) item_id: ItemId,
    #[serde(rename = "LinkURL", default)]
    pub(crate) url: String,
    #[serde(default)]
    pub(crate) encrypted_link_key: String,
    #[serde(default)]
    pub(crate) link_key_share_key_rotation: i64,
    #[serde(default)]
    pub(crate) active: bool,
    #[serde(default)]
    pub(crate) link_key_encrypted_with_item_key: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct SealedLinkContent {
    pub(crate) contents: String,
    pub(crate) item_key: String,
    #[serde(default)]
    pub(crate) files_token: Option<String>,
    #[serde(default)]
    pub(crate) content_format_version: i32,
    #[serde(default)]
    pub(crate) read_count: i64,
    #[serde(default)]
    pub(crate) max_read_count: Option<i64>,
    #[serde(default, with = "rikka_proton_api::unix_seconds")]
    pub(crate) expiration_time: Timestamp,
}
