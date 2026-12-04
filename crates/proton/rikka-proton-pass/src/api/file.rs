use jiff::Timestamp;
use serde::{Deserialize, Deserializer, Serialize};

use crate::identifier::{ChunkId, FileId};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct FileChunk {
    #[serde(rename = "ChunkID")]
    id: ChunkId,
    #[serde(default)]
    index: usize,
    #[serde(default)]
    size: u64,
}

impl FileChunk {
    #[must_use]
    pub fn id(&self) -> &ChunkId {
        &self.id
    }

    #[must_use]
    pub fn index(&self) -> usize {
        self.index
    }

    #[must_use]
    pub fn size(&self) -> u64 {
        self.size
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct FileResponse {
    #[serde(rename = "FileID")]
    id: FileId,
    #[serde(rename = "PersistentFileUID", default)]
    uid: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    metadata: String,
    #[serde(default)]
    file_key: String,
    #[serde(default)]
    encryption_version: Option<i32>,
    #[serde(default, deserialize_with = "number_or_text")]
    item_key_rotation: i64,
    #[serde(default)]
    chunks: Vec<FileChunk>,
    #[serde(default)]
    revision_added: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    revision_removed: Option<i64>,
    #[serde(default, with = "rikka_proton_api::unix_seconds")]
    create_time: Timestamp,
    #[serde(default, with = "rikka_proton_api::unix_seconds")]
    modify_time: Timestamp,
}

impl FileResponse {
    #[must_use]
    pub fn id(&self) -> &FileId {
        &self.id
    }

    #[must_use]
    pub fn uid(&self) -> &str {
        &self.uid
    }

    #[must_use]
    pub fn size(&self) -> u64 {
        self.size
    }

    #[must_use]
    pub fn metadata(&self) -> &str {
        &self.metadata
    }

    #[must_use]
    pub fn file_key(&self) -> &str {
        &self.file_key
    }

    #[must_use]
    pub fn encryption_version(&self) -> i32 {
        self.encryption_version.unwrap_or(1)
    }

    #[must_use]
    pub fn item_key_rotation(&self) -> i64 {
        self.item_key_rotation
    }

    #[must_use]
    pub fn chunks(&self) -> &[FileChunk] {
        &self.chunks
    }

    #[must_use]
    pub fn revision_added(&self) -> i64 {
        self.revision_added
    }

    #[must_use]
    pub fn revision_removed(&self) -> Option<i64> {
        self.revision_removed
    }

    #[must_use]
    pub fn create_time(&self) -> Timestamp {
        self.create_time
    }

    #[must_use]
    pub fn modify_time(&self) -> Timestamp {
        self.modify_time
    }
}

fn number_or_text<'de, D: Deserializer<'de>>(deserializer: D) -> Result<i64, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum NumberOrText {
        Number(i64),
        Text(String),
    }

    match NumberOrText::deserialize(deserializer)? {
        NumberOrText::Number(number) => Ok(number),
        NumberOrText::Text(text) => text.parse().map_err(serde::de::Error::custom),
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct CreatePendingFileRequest {
    pub(crate) metadata: String,
    pub(crate) chunk_count: usize,
    pub(crate) encryption_version: i32,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct LinkFilesRequest {
    #[serde(rename = "ItemRevision")]
    pub(crate) revision: i64,
    #[serde(rename = "FilesToAdd")]
    pub(crate) add: Vec<EncryptedFileKey>,
    #[serde(rename = "FilesToRemove")]
    pub(crate) remove: Vec<FileId>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct EncryptedFileKey {
    #[serde(rename = "FileID")]
    pub(crate) id: FileId,
    #[serde(rename = "FileKey")]
    pub(crate) key: String,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct FilePage {
    #[serde(rename = "Files", default)]
    pub(crate) files: Vec<FileResponse>,
    #[serde(rename = "LastID", default)]
    pub(crate) last_id: Option<String>,
}
