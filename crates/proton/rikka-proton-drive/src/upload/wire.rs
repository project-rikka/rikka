use jiff::Timestamp;
use rikka_proton_account::AddressId;
use serde::{Deserialize, Serialize};

use crate::identifier::{LinkId, RevisionId, VolumeId};
use crate::photo_properties::PhotoTag;
use crate::thumbnail::ThumbnailType;

#[derive(Debug, Serialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct CreateFileRequest<'a> {
    pub(super) name: &'a str,
    pub(super) hash: &'a str,
    #[serde(rename = "MIMEType")]
    pub(super) media_type: &'a str,
    #[serde(rename = "ParentLinkID")]
    pub(super) parent_link_id: &'a LinkId,
    pub(super) node_key: &'a str,
    pub(super) node_passphrase: &'a str,
    pub(super) node_passphrase_signature: &'a str,
    pub(super) content_key_packet: &'a str,
    pub(super) content_key_packet_signature: &'a str,
    pub(super) signature_address: &'a str,
    #[serde(rename = "ClientUID")]
    pub(super) client_uid: Option<&'a str>,
}

#[derive(Debug, Serialize)]
pub(super) struct BlocksRequest<'a> {
    #[serde(rename = "AddressID")]
    pub(super) address_id: &'a AddressId,
    #[serde(rename = "VolumeID")]
    pub(super) volume_id: &'a VolumeId,
    #[serde(rename = "LinkID")]
    pub(super) link_id: &'a LinkId,
    #[serde(rename = "RevisionID")]
    pub(super) revision_id: &'a RevisionId,
    #[serde(rename = "BlockList")]
    pub(super) block_list: Vec<BlockRequest<'a>>,
    #[serde(rename = "ThumbnailList")]
    pub(super) thumbnail_list: Vec<ThumbnailRequest>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct ThumbnailRequest {
    #[serde(rename = "Type")]
    pub(super) kind: i32,
    pub(super) size: u64,
    pub(super) hash: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct BlockRequest<'a> {
    pub(super) index: u32,
    pub(super) size: u64,
    pub(super) hash: String,
    #[serde(rename = "EncSignature")]
    pub(super) encrypted_signature: &'a str,
    pub(super) verifier: VerifierToken,
}

#[derive(Debug, Serialize)]
pub(super) struct VerifierToken {
    #[serde(rename = "Token")]
    pub(super) token: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct CommitRequest<'a> {
    pub(super) manifest_signature: &'a str,
    pub(super) signature_address: &'a str,
    #[serde(rename = "XAttr")]
    pub(super) extended_attributes: &'a str,
    pub(super) checksum_verified: bool,
    pub(super) photo: Option<PhotoCommit<'a>>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct PhotoCommit<'a> {
    #[serde(with = "rikka_proton_api::unix_seconds")]
    pub(super) capture_time: Timestamp,
    pub(super) content_hash: String,
    #[serde(rename = "MainPhotoLinkID")]
    pub(super) main_photo_link_id: Option<&'a LinkId>,
    pub(super) exif: Option<&'a str>,
    pub(super) tags: &'a [PhotoTag],
}

#[derive(Debug, Deserialize)]
pub(super) struct CreateFileResponse {
    #[serde(rename = "File")]
    pub(super) file: CreatedFile,
}

#[derive(Debug, Deserialize)]
pub(super) struct CreatedFile {
    #[serde(rename = "ID")]
    pub(super) id: LinkId,
    #[serde(rename = "RevisionID")]
    pub(super) revision_id: RevisionId,
}

#[derive(Debug, Deserialize)]
pub(super) struct VerificationResponse {
    #[serde(rename = "VerificationCode")]
    pub(super) code: String,
    #[serde(rename = "ContentKeyPacket")]
    pub(super) content_key_packet: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct BlocksResponse {
    #[serde(default)]
    pub(super) upload_links: Vec<UploadLink>,
    #[serde(default)]
    pub(super) thumbnail_links: Vec<UploadLink>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct UploadLink {
    #[serde(default)]
    pub(super) index: Option<u32>,
    #[serde(default)]
    pub(super) thumbnail_type: Option<ThumbnailType>,
    #[serde(default)]
    pub(super) token: String,
    #[serde(rename = "BareURL", default)]
    pub(super) bare_url: String,
    #[serde(rename = "URL", default)]
    pub(super) url: String,
}

impl UploadLink {
    pub(super) fn address(&self) -> &str {
        match self.bare_url.is_empty() {
            true => &self.url,
            false => &self.bare_url,
        }
    }
}
