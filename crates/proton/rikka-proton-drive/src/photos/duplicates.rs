use serde::{Deserialize, Serialize};

use crate::client::DriveClient;
use crate::error::Result;
use crate::identifier::{LinkId, RevisionId, VolumeId};
use crate::link::LinkState;
use crate::photos::library::PhotoLibrary;

#[derive(Debug, Clone, Deserialize)]
pub struct PhotoDuplicate {
    #[serde(rename = "Hash")]
    pub name_hash: String,
    #[serde(rename = "ContentHash", default)]
    pub content_hash: Option<String>,
    #[serde(rename = "LinkState", default)]
    pub state: LinkState,
    #[serde(rename = "LinkID", default)]
    pub link_id: Option<LinkId>,
    #[serde(rename = "RevisionID", default)]
    pub revision_id: Option<RevisionId>,
    #[serde(rename = "ClientUID", default)]
    pub client_uid: Option<String>,
}

impl DriveClient {
    pub async fn photo_duplicates(
        &self,
        volume: &VolumeId,
        name_hashes: &[String],
    ) -> Result<Vec<PhotoDuplicate>> {
        Ok(self
            .api()
            .post(format!("drive/volumes/{volume}/photos/duplicates"))
            .json(&DuplicatesRequest { name_hashes })
            .send_field_or_default("DuplicateHashes")
            .await?)
    }

    pub async fn find_photo_duplicates(
        &self,
        library: &PhotoLibrary,
        name: &str,
        sha1: &str,
    ) -> Result<Vec<LinkId>> {
        let hash_key = library.root().hash_key()?;
        let name_hash = hash_key.hash(name);
        let content_hash = hash_key.hash(&sha1.to_ascii_lowercase());

        let found = self
            .photo_duplicates(library.volume_id(), std::slice::from_ref(&name_hash))
            .await?;

        Ok(found
            .into_iter()
            .filter(|duplicate| {
                duplicate.state == LinkState::Active
                    && duplicate.name_hash == name_hash
                    && duplicate.content_hash.as_deref() == Some(content_hash.as_str())
            })
            .filter_map(|duplicate| duplicate.link_id)
            .collect())
    }
}

#[derive(Debug, Serialize)]
struct DuplicatesRequest<'a> {
    #[serde(rename = "NameHashes")]
    name_hashes: &'a [String],
}
