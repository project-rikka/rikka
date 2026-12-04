use jiff::Timestamp;
use rikka_proton_api::wire_enum;
use serde::Deserialize;

use crate::identifier::{LinkId, ShareId, VolumeId};

wire_enum! {
    pub enum VolumeState: default Active {
        Active = 1,
        Deleted = 2,
        Locked = 3,
    }
}

wire_enum! {
    pub enum VolumeType: default Regular {
        Regular = 1,
        Photo = 2,
        Organization = 3,
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct VolumeShare {
    #[serde(rename = "ShareID")]
    pub id: ShareId,
    #[serde(rename = "LinkID", default)]
    pub link_id: LinkId,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Volume {
    #[serde(rename = "VolumeID")]
    pub id: VolumeId,
    #[serde(rename = "Share")]
    pub share: VolumeShare,
    #[serde(rename = "State", default)]
    pub state: VolumeState,
    #[serde(rename = "Type", default)]
    pub kind: VolumeType,
    #[serde(rename = "UsedSpace", default)]
    pub used_space: i64,
    #[serde(
        rename = "CreateTime",
        default,
        deserialize_with = "rikka_proton_api::unix_seconds::optional::deserialize"
    )]
    pub created_at: Option<Timestamp>,
}

impl Volume {
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.state == VolumeState::Active
    }
}
