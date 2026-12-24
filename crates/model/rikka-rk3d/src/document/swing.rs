use std::collections::BTreeSet;

use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::key::Key;
use crate::reference::ElementRef;

/// Bones that swing: hair, skirts, ribbons.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Swing {
    pub key: Key,
    pub name: String,
    /// From the root outwards. A bone follows its parent; several may share one.
    pub joints: Vec<SwingJoint>,
    pub radius: f32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colliders: Vec<ElementRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vrm: Option<VrmSpring>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub physbone: Option<PhysBone>,
}

/// A bone of a chain and the VRM values that differ from the chain's own.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SwingJoint {
    pub bone: ElementRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stiffness: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drag: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gravity_power: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gravity_direction: Option<Vec3>,
}

impl SwingJoint {
    #[must_use]
    pub fn new(bone: ElementRef) -> SwingJoint {
        SwingJoint {
            bone,
            radius: None,
            stiffness: None,
            drag: None,
            gravity_power: None,
            gravity_direction: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VrmSpring {
    pub stiffness: f32,
    pub drag: f32,
    pub gravity_power: f32,
    pub gravity_direction: Vec3,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub center: Option<ElementRef>,
}

impl Default for VrmSpring {
    fn default() -> VrmSpring {
        VrmSpring {
            stiffness: 1.0,
            drag: 0.5,
            gravity_power: 0.0,
            gravity_direction: Vec3::NEG_Y,
            center: None,
        }
    }
}

/// A value along the chain: `value` times the curve, or `value` everywhere without one.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Curve {
    pub value: f32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<CurveKey>,
}

impl From<f32> for Curve {
    fn from(value: f32) -> Curve {
        Curve {
            value,
            keys: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CurveKey {
    pub time: f32,
    pub value: f32,
    pub in_slope: f32,
    pub out_slope: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PhysBoneVersion {
    #[serde(rename = "1.0")]
    V1_0,
    #[default]
    #[serde(rename = "1.1")]
    V1_1,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PhysBoneIntegration {
    #[default]
    Simplified,
    Advanced,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MultiChild {
    #[default]
    Ignore,
    First,
    Average,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Immobile {
    #[default]
    AllMotion,
    World,
}

/// Who may do something to a PhysBone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Permission {
    pub myself: bool,
    pub others: bool,
}

impl Permission {
    pub const EVERYONE: Permission = Permission {
        myself: true,
        others: true,
    };
    pub const NOBODY: Permission = Permission {
        myself: false,
        others: false,
    };
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LimitKind {
    #[default]
    None,
    Angle,
    Hinge,
    Polar,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limit {
    pub kind: LimitKind,
    pub max_angle_x: Curve,
    pub max_angle_z: Curve,
    /// Pitch, roll and yaw in degrees.
    pub rotation: Vec3,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rotation_x_keys: Vec<CurveKey>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rotation_y_keys: Vec<CurveKey>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rotation_z_keys: Vec<CurveKey>,
}

impl Default for Limit {
    fn default() -> Limit {
        Limit {
            kind: LimitKind::None,
            max_angle_x: Curve::from(45.0),
            max_angle_z: Curve::from(45.0),
            rotation: Vec3::ZERO,
            rotation_x_keys: Vec::new(),
            rotation_y_keys: Vec::new(),
            rotation_z_keys: Vec::new(),
        }
    }
}

/// Every setting of a VRChat PhysBone. The first joint of the swing is its root.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PhysBone {
    pub version: PhysBoneVersion,
    pub integration: PhysBoneIntegration,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub ignored: BTreeSet<ElementRef>,
    pub ignore_other_physbones: bool,
    pub endpoint: Vec3,
    pub multi_child: MultiChild,
    pub pull: Curve,
    pub spring: Curve,
    pub stiffness: Curve,
    pub gravity: Curve,
    pub gravity_falloff: Curve,
    pub immobile_kind: Immobile,
    pub immobile: Curve,
    pub collision: Permission,
    /// The curve that scales the swing's radius along the chain.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub radius_keys: Vec<CurveKey>,
    pub limit: Limit,
    pub grabbing: Permission,
    pub posing: Permission,
    pub snap_to_hand: bool,
    pub grab_movement: f32,
    pub max_stretch: Curve,
    pub max_squish: Curve,
    pub stretch_motion: Curve,
    pub animated: bool,
    pub reset_when_disabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parameter: Option<String>,
}

impl Default for PhysBone {
    fn default() -> PhysBone {
        PhysBone {
            version: PhysBoneVersion::V1_1,
            integration: PhysBoneIntegration::Simplified,
            ignored: BTreeSet::new(),
            ignore_other_physbones: true,
            endpoint: Vec3::ZERO,
            multi_child: MultiChild::Ignore,
            pull: Curve::from(0.2),
            spring: Curve::from(0.2),
            stiffness: Curve::from(0.2),
            gravity: Curve::default(),
            gravity_falloff: Curve::default(),
            immobile_kind: Immobile::AllMotion,
            immobile: Curve::default(),
            collision: Permission::EVERYONE,
            radius_keys: Vec::new(),
            limit: Limit::default(),
            grabbing: Permission::EVERYONE,
            posing: Permission::EVERYONE,
            snap_to_hand: false,
            grab_movement: 0.5,
            max_stretch: Curve::default(),
            max_squish: Curve::default(),
            stretch_motion: Curve::default(),
            animated: false,
            reset_when_disabled: false,
            parameter: None,
        }
    }
}
