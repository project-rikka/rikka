use std::collections::{BTreeMap, BTreeSet};

use glam::{Quat, Vec3};
use rikka_model_core::HumanBone;
use serde::{Deserialize, Serialize};

use crate::key::Key;
use crate::reference::{ElementRef, PartRef};

/// Settings of the whole model for one target each.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Targets {
    pub vrchat: Option<VrchatTarget>,
    pub vrm: Option<VrmTarget>,
    pub mmd: Option<MmdTarget>,
    pub engine: Option<EngineTarget>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LipSync {
    #[default]
    None,
    JawBone,
    JawMorph,
    /// Uses the expressions whose role is a viseme.
    Visemes,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PerformanceRank {
    Excellent,
    Good,
    Medium,
    Poor,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VrchatTarget {
    /// Where the wearer looks from, in the space of the model.
    pub viewpoint: Vec3,
    pub lip_sync: LipSync,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eyes: Option<EyeLook>,
    #[serde(default, skip_serializing_if = "StandardColliders::is_empty")]
    pub colliders: StandardColliders,
    pub face_tracking: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rank: Option<PerformanceRank>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mobile_rank: Option<PerformanceRank>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub menu: Option<OutfitMenu>,
}

/// The turns of both eyes when they look to one side.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LookRotations {
    pub straight: Quat,
    pub up: Quat,
    pub down: Quat,
    pub left: Quat,
    pub right: Quat,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EyeLook {
    pub left_eye: LookRotations,
    pub right_eye: LookRotations,
    pub excitement: f32,
    pub confidence: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eyelids: Option<Eyelids>,
}

/// The morphs that close the lids.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Eyelids {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blink: Option<ElementRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub looking_up: Option<ElementRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub looking_down: Option<ElementRef>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum ColliderUse {
    #[default]
    Automatic,
    Disabled,
    Custom {
        bone: ElementRef,
        position: Vec3,
        rotation: Quat,
        radius: f32,
        height: f32,
    },
}

/// Changes to the collision shapes VRChat gives every avatar, by the bone they sit on.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct StandardColliders(pub BTreeMap<HumanBone, ColliderUse>);

impl StandardColliders {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// The outfits one avatar changes between while it is worn.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutfitMenu {
    pub outfits: Vec<Key>,
    pub first: Key,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AvatarPermission {
    #[default]
    OnlyAuthor,
    OnlySeparatelyLicensedPerson,
    Everyone,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CommercialUsage {
    #[default]
    PersonalNonProfit,
    PersonalProfit,
    Corporation,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CreditNotation {
    #[default]
    Required,
    Unnecessary,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Modification {
    #[default]
    Prohibited,
    AllowModification,
    AllowModificationRedistribution,
}

/// The terms a VRM file carries. The name and the authors are the model's own.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VrmMeta {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copyright: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub references: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub third_party_licenses: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumbnail: Option<ElementRef>,
    pub license_url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other_license_url: Option<String>,
    pub avatar_permission: AvatarPermission,
    pub commercial_usage: CommercialUsage,
    pub credit_notation: CreditNotation,
    pub modification: Modification,
    pub allow_redistribution: bool,
    pub allow_excessively_violent_usage: bool,
    pub allow_excessively_sexual_usage: bool,
    pub allow_political_or_religious_usage: bool,
    pub allow_antisocial_or_hate_usage: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LookAtKind {
    #[default]
    Bone,
    Expression,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LookRange {
    pub input_max_degrees: f32,
    pub output_scale: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LookAt {
    pub kind: LookAtKind,
    pub offset_from_head: Vec3,
    pub horizontal_inner: LookRange,
    pub horizontal_outer: LookRange,
    pub vertical_down: LookRange,
    pub vertical_up: LookRange,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FirstPerson {
    #[default]
    Auto,
    Both,
    ThirdPersonOnly,
    FirstPersonOnly,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VrmTarget {
    pub meta: VrmMeta,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look_at: Option<LookAt>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub first_person: BTreeMap<PartRef, FirstPerson>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legacy: Option<LegacyVrm>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LegacyUser {
    #[default]
    OnlyAuthor,
    ExplicitlyLicensedPerson,
    Everyone,
}

/// What VRM 0.x says and 1.0 does not.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LegacyVrm {
    pub allowed_user: LegacyUser,
    pub violent_usage: bool,
    pub sexual_usage: bool,
    pub commercial_usage: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other_permission_url: Option<String>,
    /// The license by its name in the VRM 0.x schema.
    pub license: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other_license_url: Option<String>,
    pub muscles: Muscles,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub bone_limits: BTreeMap<HumanBone, BoneLimit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_person_bone: Option<ElementRef>,
    pub gaze_curves: GazeCurves,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub expressions: Vec<LegacyExpression>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Muscles {
    pub arm_stretch: f32,
    pub leg_stretch: f32,
    pub upper_arm_twist: f32,
    pub lower_arm_twist: f32,
    pub upper_leg_twist: f32,
    pub lower_leg_twist: f32,
    pub feet_spacing: f32,
    pub has_translation_dof: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BoneLimit {
    pub use_default_values: bool,
    pub min: Vec3,
    pub max: Vec3,
    pub center: Vec3,
    pub axis_length: f32,
}

/// Keys of time, value and both slopes, one after another.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GazeCurves {
    pub horizontal_inner: Vec<f32>,
    pub horizontal_outer: Vec<f32>,
    pub vertical_down: Vec<f32>,
    pub vertical_up: Vec<f32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LegacyExpression {
    pub expression: Key,
    pub group_name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub material_values: Vec<LegacyMaterialValue>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LegacyMaterialValue {
    pub material: ElementRef,
    pub property: String,
    pub value: Vec<f32>,
}

/// What a PMX file says about the whole model.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MmdTarget {
    pub english_name: String,
    pub comment: String,
    pub english_comment: String,
    /// Every bone in the order MMD lists and evaluates them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bones: Vec<MmdBone>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub frames: Vec<DisplayFrame>,
    /// The order in which materials are drawn.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub materials: Vec<MmdMaterialSlot>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MmdMaterialSlot {
    pub part: PartRef,
    pub material: Key,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum MmdTail {
    None,
    Offset { offset: Vec3 },
    Bone { bone: ElementRef },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MmdBone {
    pub bone: ElementRef,
    pub layer: i32,
    pub rotatable: bool,
    pub translatable: bool,
    pub visible: bool,
    pub operable: bool,
    pub after_physics: bool,
    pub tail: MmdTail,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixed_axis: Option<Vec3>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_axes: Option<[Vec3; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_parent: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DisplayFrame {
    pub name: String,
    pub english_name: String,
    pub special: bool,
    pub items: Vec<DisplayItem>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum DisplayItem {
    Bone { bone: ElementRef },
    Expression { expression: Key },
}

/// The physics of one part in MMD.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MmdPart {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bodies: Vec<MmdBody>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub joints: Vec<MmdJoint>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub soft_bodies: Vec<MmdSoftBody>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MmdBodyShape {
    #[default]
    Sphere,
    Box,
    Capsule,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MmdDynamics {
    #[default]
    Static,
    Dynamic,
    DynamicOnBone,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MmdBody {
    pub key: Key,
    pub name: String,
    pub english_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bone: Option<ElementRef>,
    pub group: u8,
    pub collision_mask: u16,
    pub shape: MmdBodyShape,
    pub size: Vec3,
    pub position: Vec3,
    pub rotation: Quat,
    pub mass: f32,
    pub linear_damping: f32,
    pub angular_damping: f32,
    pub restitution: f32,
    pub friction: f32,
    pub dynamics: MmdDynamics,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MmdJointKind {
    #[default]
    #[serde(rename = "spring-6dof")]
    Spring6Dof,
    #[serde(rename = "6dof")]
    SixDof,
    #[serde(rename = "point-to-point")]
    PointToPoint,
    #[serde(rename = "cone-twist")]
    ConeTwist,
    #[serde(rename = "slider")]
    Slider,
    #[serde(rename = "hinge")]
    Hinge,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MmdRange {
    pub lower: Vec3,
    pub upper: Vec3,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MmdJoint {
    pub key: Key,
    pub name: String,
    pub english_name: String,
    pub kind: MmdJointKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first: Option<ElementRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub second: Option<ElementRef>,
    pub position: Vec3,
    pub rotation: Quat,
    pub translation: MmdRange,
    pub turn: MmdRange,
    pub translation_spring: Vec3,
    pub turn_spring: Vec3,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MmdSoftBodyShape {
    #[default]
    TriMesh,
    Rope,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MmdAeroModel {
    #[default]
    VertexPoint,
    VertexTwoSided,
    VertexOneSided,
    FaceTwoSided,
    FaceOneSided,
}

/// How a soft body moves and collides.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MmdSoftBodyConfig {
    pub velocity_correction: f32,
    pub damping: f32,
    pub drag: f32,
    pub lift: f32,
    pub pressure: f32,
    pub volume_conservation: f32,
    pub dynamic_friction: f32,
    pub pose_matching: f32,
    pub rigid_contact_hardness: f32,
    pub kinetic_contact_hardness: f32,
    pub soft_contact_hardness: f32,
    pub anchor_hardness: f32,
}

/// How the clusters of a soft body collide.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MmdClusterConfig {
    pub soft_rigid_hardness: f32,
    pub soft_kinetic_hardness: f32,
    pub soft_soft_hardness: f32,
    pub soft_rigid_impulse_split: f32,
    pub soft_kinetic_impulse_split: f32,
    pub soft_soft_impulse_split: f32,
}

/// How often each solver of a soft body runs in a step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MmdSolverSteps {
    pub velocity: i32,
    pub position: i32,
    pub drift: i32,
    pub cluster: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MmdStiffness {
    pub linear: f32,
    pub area: f32,
    pub volume: f32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MmdAnchor {
    pub body: ElementRef,
    /// The id of a point of the part.
    pub point: u32,
    pub near: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MmdSoftBody {
    pub key: Key,
    pub name: String,
    pub english_name: String,
    pub shape: MmdSoftBodyShape,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<Key>,
    pub group: u8,
    pub collision_mask: u16,
    pub bending_links: bool,
    pub clusters: bool,
    pub link_crossing: bool,
    pub bending_distance: i32,
    pub cluster_count: i32,
    pub mass: f32,
    pub margin: f32,
    pub aero_model: MmdAeroModel,
    pub config: MmdSoftBodyConfig,
    pub cluster: MmdClusterConfig,
    pub iterations: MmdSolverSteps,
    pub stiffness: MmdStiffness,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub anchors: Vec<MmdAnchor>,
    /// Ids of points that do not move.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub pins: BTreeSet<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EngineTarget {
    /// The share of the picture's height below which a level replaces the full mesh.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub level_heights: BTreeMap<Key, f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_influences: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub collisions: Vec<EngineCollision>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EngineCollision {
    pub key: Key,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bone: Option<ElementRef>,
    pub position: Vec3,
    pub rotation: Quat,
    pub shape: EngineShape,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum EngineShape {
    Box {
        size: Vec3,
    },
    Sphere {
        radius: f32,
    },
    Capsule {
        radius: f32,
        height: f32,
    },
    /// The hull of a part's points.
    Hull {
        part: PartRef,
    },
}
