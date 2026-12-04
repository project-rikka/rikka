use serde::{Deserialize, Serialize};

use crate::identifier::{FolderId, VaultId};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct FolderResponse {
    #[serde(rename = "FolderID")]
    pub folder_id: FolderId,
    #[serde(rename = "VaultID", default)]
    pub vault_id: VaultId,
    #[serde(
        rename = "ParentFolderID",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub parent_folder_id: Option<FolderId>,
    #[serde(default)]
    pub key_rotation: i64,
    #[serde(default)]
    pub folder_key: String,
    #[serde(default)]
    pub content_format_version: i32,
    #[serde(default)]
    pub content: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct CreateFolderRequest {
    #[serde(
        rename = "ParentFolderID",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub(crate) parent_folder_id: Option<FolderId>,
    pub(crate) content_format_version: i32,
    pub(crate) content: String,
    pub(crate) key_rotation: i64,
    pub(crate) folder_key: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct FolderContentRequest {
    pub(crate) key_rotation: i64,
    pub(crate) content_format_version: i32,
    pub(crate) content: String,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct UpdateFolderRequest {
    #[serde(rename = "Content")]
    pub(crate) content: FolderContentRequest,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct FolderKeyRequest {
    pub(crate) key_rotation: i64,
    pub(crate) folder_key: String,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct MoveFolderRequest {
    #[serde(
        rename = "ParentFolderID",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub(crate) parent_folder_id: Option<FolderId>,
    #[serde(rename = "FolderKeys")]
    pub(crate) folder_keys: Vec<FolderKeyRequest>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct DeleteFoldersRequest {
    #[serde(rename = "FolderIDs")]
    pub(crate) folder_ids: Vec<FolderId>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct FolderPage {
    #[serde(default)]
    pub(crate) folders: Vec<FolderResponse>,
    #[serde(default)]
    pub(crate) last_token: Option<String>,
}
