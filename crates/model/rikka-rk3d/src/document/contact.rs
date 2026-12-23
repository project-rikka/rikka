use std::collections::BTreeSet;

use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

use crate::key::Key;
use crate::reference::ElementRef;

/// A VRChat contact, which notices or is noticed by others.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Contact {
    pub key: Key,
    pub name: String,
    pub bone: ElementRef,
    pub shape: ContactShape,
    pub position: Vec3,
    pub rotation: Quat,
    pub tags: BTreeSet<String>,
    pub content: BTreeSet<ContactContent>,
    pub local_only: bool,
    /// Present on a receiver, absent on a sender.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub receiver: Option<Receiver>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum ContactShape {
    Sphere { radius: f32 },
    Capsule { radius: f32, height: f32 },
    Box { size: Vec3 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ContactContent {
    Avatar,
    World,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Receiver {
    pub kind: ReceiverKind,
    pub allow_self: bool,
    pub allow_others: bool,
    pub parameter: String,
    pub value: f32,
    pub min_velocity: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReceiverKind {
    Constant,
    OnEnter,
    Proximity,
}
