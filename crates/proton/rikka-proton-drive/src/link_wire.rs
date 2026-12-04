use jiff::Timestamp;
use serde::Deserialize;

use crate::identifier::LinkId;
use crate::link::{ActiveRevision, FileProperties, FolderProperties, Link, LinkState, LinkType};
use crate::photo_properties::{AlbumProperties, PhotoInfo, PhotoProperties};
use crate::role::Role;
use crate::sharing_details::SharingDetails;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct LinkDetails {
    link: LinkDto,
    #[serde(default)]
    file: Option<FileDto>,
    #[serde(default)]
    folder: Option<FolderDto>,
    #[serde(default)]
    album: Option<AlbumDto>,
    #[serde(default)]
    photo: Option<PhotoFileDto>,
    #[serde(default)]
    sharing: Option<SharingDetails>,
    #[serde(default)]
    membership: Option<MembershipDto>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct LinkDto {
    #[serde(rename = "LinkID")]
    id: LinkId,
    #[serde(rename = "Type", default)]
    kind: LinkType,
    #[serde(rename = "ParentLinkID", default)]
    parent_id: Option<LinkId>,
    #[serde(default)]
    state: LinkState,
    #[serde(
        rename = "CreateTime",
        default,
        deserialize_with = "rikka_proton_api::unix_seconds::optional::deserialize"
    )]
    created_at: Option<Timestamp>,
    #[serde(
        rename = "ModifyTime",
        default,
        deserialize_with = "rikka_proton_api::unix_seconds::optional::deserialize"
    )]
    modified_at: Option<Timestamp>,
    #[serde(
        rename = "TrashTime",
        default,
        deserialize_with = "rikka_proton_api::unix_seconds::optional::deserialize"
    )]
    trashed_at: Option<Timestamp>,
    name: String,
    #[serde(rename = "NameHash", default)]
    hash: Option<String>,
    node_key: String,
    node_passphrase: String,
    #[serde(default)]
    node_passphrase_signature: Option<String>,
    #[serde(default)]
    signature_email: Option<String>,
    #[serde(default)]
    name_signature_email: Option<String>,
    #[serde(default)]
    owned_by: Option<OwnedBy>,
    #[serde(default)]
    direct_permissions: Option<Role>,
}

#[derive(Debug, Deserialize)]
struct OwnedBy {
    #[serde(rename = "Email", default)]
    email: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct FileDto {
    #[serde(default)]
    active_revision: Option<ActiveRevision>,
    #[serde(rename = "TotalEncryptedSize", default)]
    total_size: i64,
    #[serde(default)]
    content_key_packet: Option<String>,
    #[serde(default)]
    content_key_packet_signature: Option<String>,
    #[serde(default)]
    media_type: Option<String>,
}

#[derive(Debug, Deserialize)]
struct FolderDto {
    #[serde(rename = "NodeHashKey", default)]
    node_hash_key: Option<String>,
    #[serde(rename = "XAttr", default)]
    extended_attributes: Option<String>,
}

#[derive(Debug, Deserialize)]
struct AlbumDto {
    #[serde(flatten)]
    properties: AlbumProperties,
    #[serde(rename = "XAttr", default)]
    extended_attributes: Option<String>,
}

#[derive(Debug, Deserialize)]
struct PhotoFileDto {
    #[serde(flatten)]
    file: FileDto,
    #[serde(flatten)]
    info: PhotoInfo,
    #[serde(flatten)]
    properties: PhotoProperties,
}

#[derive(Debug, Deserialize)]
struct MembershipDto {
    #[serde(rename = "Permissions", default)]
    permissions: Option<Role>,
}

impl From<LinkDetails> for Link {
    fn from(details: LinkDetails) -> Link {
        let LinkDetails {
            link,
            file,
            folder,
            album,
            photo,
            sharing,
            membership,
        } = details;

        let (file, photo_info, photo) = match (file, photo) {
            (_, Some(photo)) => (Some(photo.file), Some(photo.info), Some(photo.properties)),
            (file, None) => (file, None, None),
        };
        let media_type = file
            .as_ref()
            .and_then(|file| file.media_type.clone())
            .unwrap_or_default();
        let size = file.as_ref().map_or(0, |file| file.total_size);
        let extended_attributes = match (&file, &folder, &album) {
            (Some(file), _, _) => file
                .active_revision
                .as_ref()
                .and_then(|revision| revision.extended_attributes().map(str::to_owned)),
            (None, Some(folder), _) => folder.extended_attributes.clone(),
            (None, None, Some(album)) => album.extended_attributes.clone(),
            (None, None, None) => None,
        };

        Link {
            id: link.id,
            parent_id: link.parent_id,
            volume_id: None,
            kind: link.kind,
            state: link.state,
            name: link.name,
            hash: link.hash.filter(|hash| !hash.is_empty()),
            media_type,
            size,
            node_key: link.node_key,
            node_passphrase: link.node_passphrase,
            node_passphrase_signature: link.node_passphrase_signature,
            signature_email: link.signature_email,
            name_signature_email: link.name_signature_email,
            extended_attributes,
            file: file.map(|file| FileProperties {
                content_key_packet: file.content_key_packet,
                content_key_packet_signature: file.content_key_packet_signature,
                active_revision: file
                    .active_revision
                    .map(|revision| revision.with_photo(photo_info)),
            }),
            folder: folder.map(|folder| FolderProperties {
                node_hash_key: folder.node_hash_key,
            }),
            album: album.map(|album| album.properties),
            photo,
            sharing,
            permissions: link
                .direct_permissions
                .or(membership.and_then(|membership| membership.permissions)),
            owner: link.owned_by.and_then(|owner| owner.email),
            created_at: link.created_at,
            modified_at: link.modified_at,
            trashed_at: link.trashed_at,
        }
    }
}
