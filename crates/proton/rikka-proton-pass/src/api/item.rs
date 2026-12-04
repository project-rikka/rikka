use jiff::Timestamp;
use rikka_proton_api::wire_enum;
use serde::{Deserialize, Serialize};

use crate::identifier::{FolderId, ItemId, ShareId};

wire_enum! {
    pub enum ItemState: default Active {
        Active = 1,
        Trashed = 2,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ItemRevision {
    #[serde(rename = "ItemID")]
    pub item_id: ItemId,
    #[serde(default)]
    pub revision: i64,
    #[serde(default)]
    pub content_format_version: i32,
    #[serde(default)]
    pub key_rotation: i64,
    #[serde(default)]
    pub content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_key: Option<String>,
    #[serde(default)]
    pub state: ItemState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alias_email: Option<String>,
    #[serde(default, with = "rikka_proton_api::unix_seconds")]
    pub create_time: Timestamp,
    #[serde(default, with = "rikka_proton_api::unix_seconds")]
    pub modify_time: Timestamp,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "rikka_proton_api::unix_seconds::optional"
    )]
    pub last_use_time: Option<Timestamp>,
    #[serde(default, with = "rikka_proton_api::unix_seconds")]
    pub revision_time: Timestamp,
    #[serde(default)]
    pub pinned: bool,
    #[serde(
        default,
        with = "rikka_proton_api::unix_seconds::optional",
        skip_serializing_if = "Option::is_none"
    )]
    pub pin_time: Option<Timestamp>,
    #[serde(default)]
    pub flags: i64,
    #[serde(default)]
    pub share_count: i64,
    #[serde(rename = "FolderID", default, skip_serializing_if = "Option::is_none")]
    pub folder_id: Option<FolderId>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct CreateItemRequest {
    pub(crate) key_rotation: i64,
    pub(crate) content_format_version: i32,
    pub(crate) content: String,
    pub(crate) item_key: String,
    #[serde(rename = "FolderID", default, skip_serializing_if = "Option::is_none")]
    pub(crate) folder_id: Option<FolderId>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct UpdateItemRequest {
    pub(crate) key_rotation: i64,
    pub(crate) last_revision: i64,
    pub(crate) content_format_version: i32,
    pub(crate) content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemTarget {
    #[serde(rename = "ItemID")]
    pub item_id: ItemId,
    #[serde(rename = "Revision")]
    pub revision: i64,
}

impl ItemTarget {
    #[must_use]
    pub fn new(item_id: ItemId, revision: i64) -> ItemTarget {
        ItemTarget { item_id, revision }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct TrashedItem {
    #[serde(rename = "ItemID")]
    pub item_id: ItemId,
    #[serde(default)]
    pub revision: i64,
    #[serde(default)]
    pub state: ItemState,
    #[serde(default, with = "rikka_proton_api::unix_seconds")]
    pub modify_time: Timestamp,
    #[serde(default, with = "rikka_proton_api::unix_seconds")]
    pub revision_time: Timestamp,
    #[serde(default)]
    pub flags: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemLatestKey {
    #[serde(rename = "KeyRotation")]
    pub rotation: i64,
    #[serde(rename = "Key")]
    pub key: String,
}

impl ItemLatestKey {
    pub(crate) fn new(rotation: i64, key: String) -> ItemLatestKey {
        ItemLatestKey { rotation, key }
    }
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct ItemTargets {
    #[serde(rename = "Items")]
    pub(crate) items: Vec<ItemTarget>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct LastUsedRequest {
    #[serde(rename = "LastUseTime", with = "rikka_proton_api::unix_seconds")]
    pub(crate) last_use_time: Timestamp,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct ItemFlagsRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    skip_health_check: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    skip_weak_password_check: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    skip_compromised_password_check: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    skip_reused_password_check: Option<bool>,
    #[serde(rename = "Skip2FACheck", skip_serializing_if = "Option::is_none")]
    skip_two_factor_check: Option<bool>,
}

impl ItemFlagsRequest {
    #[must_use]
    pub fn new() -> ItemFlagsRequest {
        ItemFlagsRequest::default()
    }

    #[must_use]
    pub fn skip_health_check(mut self, skip: bool) -> ItemFlagsRequest {
        self.skip_health_check = Some(skip);
        self
    }

    #[must_use]
    pub fn skip_weak_password_check(mut self, skip: bool) -> ItemFlagsRequest {
        self.skip_weak_password_check = Some(skip);
        self
    }

    #[must_use]
    pub fn skip_compromised_password_check(mut self, skip: bool) -> ItemFlagsRequest {
        self.skip_compromised_password_check = Some(skip);
        self
    }

    #[must_use]
    pub fn skip_reused_password_check(mut self, skip: bool) -> ItemFlagsRequest {
        self.skip_reused_password_check = Some(skip);
        self
    }

    #[must_use]
    pub fn skip_two_factor_check(mut self, skip: bool) -> ItemFlagsRequest {
        self.skip_two_factor_check = Some(skip);
        self
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct ItemPage {
    #[serde(rename = "RevisionsData", default)]
    pub(crate) revisions: Vec<ItemRevision>,
    #[serde(rename = "LastToken", default)]
    pub(crate) last_token: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct MoveToShareRequest {
    #[serde(rename = "ShareID")]
    pub(crate) share_id: ShareId,
    #[serde(rename = "Items")]
    pub(crate) items: Vec<MoveToShareItem>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct MoveToShareItem {
    #[serde(rename = "ItemID")]
    pub(crate) item_id: ItemId,
    #[serde(rename = "DestinationFolderID")]
    pub(crate) folder_id: Option<FolderId>,
    #[serde(rename = "ItemKeys")]
    pub(crate) keys: Vec<ItemLatestKey>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct MoveToFolderRequest {
    #[serde(rename = "FolderID")]
    pub(crate) folder_id: Option<FolderId>,
    #[serde(rename = "Items")]
    pub(crate) items: Vec<MoveToFolderItem>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct MoveToFolderItem {
    #[serde(rename = "ItemID")]
    pub(crate) item_id: ItemId,
    #[serde(rename = "ItemKeys")]
    pub(crate) keys: Vec<ItemLatestKey>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct MovedItem {
    #[serde(rename = "ItemID")]
    pub item_id: ItemId,
    #[serde(default)]
    pub revision: i64,
    #[serde(default)]
    pub state: ItemState,
    #[serde(default)]
    pub flags: i64,
    #[serde(rename = "FolderID", default, skip_serializing_if = "Option::is_none")]
    pub folder_id: Option<FolderId>,
    #[serde(default, with = "rikka_proton_api::unix_seconds")]
    pub modify_time: Timestamp,
    #[serde(default, with = "rikka_proton_api::unix_seconds")]
    pub revision_time: Timestamp,
}
