use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

use crate::key::Key;
use crate::reference::ElementRef;

/// What moves a bone besides its parent and the animation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Constraint {
    pub key: Key,
    pub bone: ElementRef,
    pub stage: ConstraintStage,
    /// Constraints of one stage run in rising order.
    pub order: i32,
    pub enabled: bool,
    pub weight: f32,
    pub rule: Rule,
}

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
#[serde(rename_all = "kebab-case")]
pub enum ConstraintStage {
    #[default]
    BeforePhysics,
    AfterPhysics,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Axes {
    pub x: bool,
    pub y: bool,
    pub z: bool,
}

impl Axes {
    pub const ALL: Axes = Axes {
        x: true,
        y: true,
        z: true,
    };
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConstraintSource {
    pub bone: ElementRef,
    pub weight: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ParentSource {
    pub bone: ElementRef,
    pub weight: f32,
    pub position_offset: Vec3,
    pub rotation_offset: Quat,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum WorldUp {
    None,
    Scene,
    Vector { direction: Vec3 },
    Bone { bone: ElementRef },
    BoneAxis { bone: ElementRef, axis: Vec3 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IkLink {
    pub bone: ElementRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limits: Option<IkLimits>,
}

/// The angles a link may turn about its own axes, in radians.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IkLimits {
    pub lower: Vec3,
    pub upper: Vec3,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Rule {
    Position {
        sources: Vec<ConstraintSource>,
        axes: Axes,
        at_rest: Vec3,
        offset: Vec3,
        local: bool,
        freeze_to_world: bool,
    },
    Rotation {
        sources: Vec<ConstraintSource>,
        axes: Axes,
        at_rest: Quat,
        offset: Quat,
        local: bool,
        freeze_to_world: bool,
    },
    Scale {
        sources: Vec<ConstraintSource>,
        axes: Axes,
        at_rest: Vec3,
        offset: Vec3,
        local: bool,
        freeze_to_world: bool,
    },
    Parent {
        sources: Vec<ParentSource>,
        position_axes: Axes,
        rotation_axes: Axes,
        position_at_rest: Vec3,
        rotation_at_rest: Quat,
        local: bool,
        freeze_to_world: bool,
    },
    Aim {
        sources: Vec<ConstraintSource>,
        axes: Axes,
        aim_axis: Vec3,
        up_axis: Vec3,
        world_up: WorldUp,
        at_rest: Quat,
        offset: Quat,
        local: bool,
        freeze_to_world: bool,
    },
    LookAt {
        sources: Vec<ConstraintSource>,
        roll: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        up: Option<ElementRef>,
        at_rest: Quat,
        offset: Quat,
        local: bool,
        freeze_to_world: bool,
    },
    /// Copies the turn about one axis.
    Roll { source: ElementRef, axis: Vec3 },
    /// Adds a share of another bone's motion, as MMD does.
    Grant {
        source: ElementRef,
        ratio: f32,
        rotation: bool,
        translation: bool,
        local: bool,
    },
    /// Turns `links` until the constrained bone reaches `goal`.
    Ik {
        goal: ElementRef,
        links: Vec<IkLink>,
        iterations: u32,
        step_angle: f32,
    },
}

impl Rule {
    /// The bones this rule reads.
    #[must_use]
    pub fn sources(&self) -> Vec<&ElementRef> {
        fn listed(sources: &[ConstraintSource]) -> Vec<&ElementRef> {
            sources.iter().map(|source| &source.bone).collect()
        }
        match self {
            Self::Position { sources, .. }
            | Self::Rotation { sources, .. }
            | Self::Scale { sources, .. } => listed(sources),
            Self::Aim {
                sources, world_up, ..
            } => {
                let mut bones = listed(sources);
                if let WorldUp::Bone { bone } | WorldUp::BoneAxis { bone, .. } = world_up {
                    bones.push(bone);
                }
                bones
            }
            Self::LookAt { sources, up, .. } => {
                let mut bones = listed(sources);
                bones.extend(up);
                bones
            }
            Self::Parent { sources, .. } => sources.iter().map(|source| &source.bone).collect(),
            Self::Roll { source, .. } | Self::Grant { source, .. } => vec![source],
            Self::Ik { goal, .. } => vec![goal],
        }
    }
}
