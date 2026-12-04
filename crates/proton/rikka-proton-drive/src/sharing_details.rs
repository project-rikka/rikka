use serde::Deserialize;

use crate::identifier::{ShareId, ShareUrlId};

#[derive(Debug, Clone, Deserialize)]
pub struct SharingDetails {
    #[serde(rename = "ShareID")]
    pub share_id: ShareId,
    #[serde(rename = "ShareURLID", default)]
    pub share_url_id: Option<ShareUrlId>,
}
