use jiff::Timestamp;
use rikka_proton_api::wire_enum;
use serde::Deserialize;

use crate::identifier::LinkId;

wire_enum! {
    pub enum PhotoTag: default Favorites {
        Favorites = 0,
        Screenshots = 1,
        Videos = 2,
        LivePhotos = 3,
        MotionPhotos = 4,
        Selfies = 5,
        Portraits = 6,
        Bursts = 7,
        Panoramas = 8,
        Raw = 9,
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct PhotoInfo {
    #[serde(
        rename = "CaptureTime",
        default,
        deserialize_with = "rikka_proton_api::unix_seconds::optional::deserialize"
    )]
    pub captured_at: Option<Timestamp>,
    #[serde(rename = "MainPhotoLinkID", default)]
    pub main_photo_id: Option<LinkId>,
    #[serde(rename = "Hash", default)]
    pub hash: Option<String>,
    #[serde(rename = "ContentHash", default)]
    pub content_hash: Option<String>,
    #[serde(rename = "RelatedPhotosLinkIDs", default)]
    pub related_ids: Vec<LinkId>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct PhotoProperties {
    #[serde(default)]
    pub albums: Vec<PhotoAlbum>,
    #[serde(default)]
    pub tags: Vec<PhotoTag>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PhotoAlbum {
    #[serde(rename = "AlbumLinkID")]
    pub album_id: LinkId,
    #[serde(rename = "Hash", default)]
    pub hash: Option<String>,
    #[serde(rename = "ContentHash", default)]
    pub content_hash: Option<String>,
    #[serde(
        rename = "AddedTime",
        default,
        deserialize_with = "rikka_proton_api::unix_seconds::optional::deserialize"
    )]
    pub added_at: Option<Timestamp>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct AlbumProperties {
    #[serde(rename = "CoverLinkID", default)]
    pub cover_id: Option<LinkId>,
    #[serde(
        rename = "LastActivityTime",
        default,
        deserialize_with = "rikka_proton_api::unix_seconds::optional::deserialize"
    )]
    pub last_activity_at: Option<Timestamp>,
    #[serde(rename = "PhotoCount", default)]
    pub photo_count: u64,
    #[serde(rename = "NodeHashKey", default)]
    pub node_hash_key: Option<String>,
}
