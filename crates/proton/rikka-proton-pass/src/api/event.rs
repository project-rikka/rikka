use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::api::item::ItemRevision;
use crate::api::share::ShareResponse;
use crate::identifier::{EventId, FolderId, ItemId, ShareId};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShareEventList {
    #[serde(
        rename = "UpdatedShare",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub updated_share: Option<ShareResponse>,
    #[serde(rename = "UpdatedItems", default)]
    pub updated_items: Vec<ItemRevision>,
    #[serde(rename = "DeletedItemIDs", default)]
    pub deleted_items: Vec<ItemId>,
    #[serde(
        rename = "NewKeyRotation",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub new_key_rotation: Option<i64>,
    #[serde(rename = "LatestEventID", default)]
    pub latest_event: EventId,
    #[serde(rename = "EventsPending", default)]
    pub pending: bool,
}

impl ShareEventList {
    pub(crate) fn into_parts(self) -> (Option<ShareResponse>, Vec<ItemRevision>) {
        (self.updated_share, self.updated_items)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserEventItem {
    #[serde(rename = "ShareID")]
    pub share_id: ShareId,
    #[serde(rename = "ItemID")]
    pub item_id: ItemId,
    #[serde(rename = "EventToken", default)]
    pub event_token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserEventShare {
    #[serde(rename = "ShareID")]
    pub share_id: ShareId,
    #[serde(rename = "EventToken", default)]
    pub event_token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserEventFolder {
    #[serde(rename = "ShareID")]
    pub share_id: ShareId,
    #[serde(rename = "FolderID")]
    pub folder_id: FolderId,
    #[serde(rename = "EventToken", default)]
    pub event_token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct UserEvents {
    #[serde(rename = "LastEventID", default)]
    pub last_event: EventId,
    #[serde(default)]
    pub items_updated: Vec<UserEventItem>,
    #[serde(default)]
    pub items_deleted: Vec<UserEventItem>,
    #[serde(rename = "AliasNoteChanged", default)]
    pub alias_notes_changed: Vec<UserEventItem>,
    #[serde(default)]
    pub shares_created: Vec<UserEventShare>,
    #[serde(default)]
    pub shares_updated: Vec<UserEventShare>,
    #[serde(default)]
    pub shares_deleted: Vec<UserEventShare>,
    #[serde(default)]
    pub folders_updated: Vec<UserEventFolder>,
    #[serde(default)]
    pub folders_deleted: Vec<UserEventFolder>,
    #[serde(default)]
    pub refresh_user: bool,
    #[serde(rename = "EventsPending", default)]
    pub pending: bool,
    #[serde(default)]
    pub full_refresh: bool,
}

impl UserEvents {
    #[must_use]
    pub fn changed_shares(&self) -> Vec<ShareId> {
        let deleted: BTreeSet<&ShareId> = self
            .shares_deleted
            .iter()
            .map(|share| &share.share_id)
            .collect();
        let changed: BTreeSet<&ShareId> = self
            .shares_created
            .iter()
            .chain(&self.shares_updated)
            .map(|share| &share.share_id)
            .chain(
                self.items_updated
                    .iter()
                    .chain(&self.items_deleted)
                    .chain(&self.alias_notes_changed)
                    .map(|item| &item.share_id),
            )
            .chain(
                self.folders_updated
                    .iter()
                    .chain(&self.folders_deleted)
                    .map(|folder| &folder.share_id),
            )
            .filter(|share| !deleted.contains(share))
            .collect();
        changed.into_iter().cloned().collect()
    }
}
