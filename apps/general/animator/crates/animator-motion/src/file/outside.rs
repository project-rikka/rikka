use animator_prop::Anchor;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::outside::{FollowKey, OutsideParent, OutsideParentKey, ParentSubject};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct OutsideParentFile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    bone: Option<String>,
    frame: u32,
    parent: ParentFile,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
enum ParentFile {
    None,
    Ground,
    Bone { figure: String, bone: String },
}

impl OutsideParentFile {
    pub(super) fn from_key(key: &OutsideParentKey) -> Self {
        Self {
            bone: key.subject.bone().map(str::to_owned),
            frame: key.frame,
            parent: match &key.parent {
                OutsideParent::Unset => ParentFile::None,
                OutsideParent::Ground => ParentFile::Ground,
                OutsideParent::Bone(anchor) => ParentFile::Bone {
                    figure: anchor.figure.clone(),
                    bone: anchor.bone.clone(),
                },
            },
        }
    }

    pub(super) fn key(self) -> Result<OutsideParentKey> {
        let subject = match self.bone {
            Some(bone) => ParentSubject::Bone(bone),
            None => ParentSubject::Root,
        };
        let parent = match self.parent {
            ParentFile::None => OutsideParent::Unset,
            ParentFile::Ground => OutsideParent::Ground,
            ParentFile::Bone { figure, bone } => {
                OutsideParent::Bone(named(subject.name(), self.frame, Anchor { figure, bone })?)
            }
        };
        Ok(OutsideParentKey {
            subject,
            frame: self.frame,
            parent,
        })
    }

    pub(super) fn track(key: &OutsideParentKey) -> String {
        key.subject.name().to_owned()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct FollowFile {
    frame: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    bone: Option<Anchor>,
}

impl FollowFile {
    pub(super) fn from_key(key: &FollowKey) -> Self {
        Self {
            frame: key.frame,
            bone: key.anchor.clone(),
        }
    }

    pub(super) fn key(&self) -> Result<FollowKey> {
        Ok(FollowKey {
            frame: self.frame,
            anchor: self
                .bone
                .clone()
                .map(|anchor| named(FollowKey::TRACK, self.frame, anchor))
                .transpose()?,
        })
    }

    pub(super) fn track() -> String {
        FollowKey::TRACK.to_owned()
    }
}

fn named(track: &str, frame: u32, anchor: Anchor) -> Result<Anchor> {
    match anchor.is_valid() {
        true => Ok(anchor),
        false => Err(Error::Unnamed {
            track: track.to_owned(),
            frame,
        }),
    }
}
