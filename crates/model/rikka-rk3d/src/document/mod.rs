mod animation;
mod approval;
mod body;
mod constraint;
mod contact;
mod expectation;
mod expression;
mod info;
mod material;
mod outfit;
mod part;
mod pose;
mod shading;
mod skeleton;
mod swing;
mod targets;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

pub use animation::{Animation, AnimationChannel, AnimationTarget, KeyInterpolation};
pub use approval::Approval;
pub use body::{Body, BodyDefinition, BodyShape, ShapeBone, ShapeMorph};
pub use constraint::{
    Axes, Constraint, ConstraintSource, ConstraintStage, IkLimits, IkLink, ParentSource, Rule,
    WorldUp,
};
pub use contact::{Contact, ContactContent, ContactShape, Receiver, ReceiverKind};
pub use expectation::{
    Expectations, FaceKinds, IslandLimit, Overlap, Relation, Symmetry, UvExpectation,
};
pub use expression::{
    BoneBind, Expression, ExpressionBind, Impulse, MaterialBind, MaterialOperation,
    MaterialProperty, MmdExpression, MmdPanel, MorphBind, Role, Suppression, TextureBind, Viseme,
};
pub use info::{Level, License, ModelInfo, ModelKind, Source};
pub use material::{
    AlphaMode, Filtering, Image, ImageFormat, LilToon, LilToonTexture, MatcapMode, Material,
    MaterialTargets, Materials, MmdMaterial, MmdSphere, MmdToon, OutlineMode, Outlined, PbrShading,
    Shaded, TextureChannelUse, TextureSlot, TextureUse, ToonKind, ToonShading, Wrapping,
};
pub use outfit::{Outfit, OutfitDefinition};
pub use part::{Covers, Part, PartDefinition, PartMaterial, PartTargets};
pub use pose::{BoneTransform, Pose, PoseRole};
pub use skeleton::{Bone, Collider, ColliderShape, RestPose, Skeleton};
pub use swing::{
    Curve, CurveKey, Immobile, Limit, LimitKind, MultiChild, Permission, PhysBone,
    PhysBoneIntegration, PhysBoneVersion, Swing, SwingJoint, VrmSpring,
};
pub use targets::{
    AvatarPermission, BoneLimit, ColliderUse, CommercialUsage, CreditNotation, DisplayFrame,
    DisplayItem, EngineCollision, EngineShape, EngineTarget, EyeLook, Eyelids, FirstPerson,
    GazeCurves, LegacyExpression, LegacyMaterialValue, LegacyUser, LegacyVrm, LipSync, LookAt,
    LookAtKind, LookRange, LookRotations, MmdAeroModel, MmdAnchor, MmdBody, MmdBodyShape, MmdBone,
    MmdClusterConfig, MmdDynamics, MmdJoint, MmdJointKind, MmdMaterialSlot, MmdPart, MmdRange,
    MmdSoftBody, MmdSoftBodyConfig, MmdSoftBodyShape, MmdSolverSteps, MmdStiffness, MmdTail,
    MmdTarget, Modification, Muscles, OutfitMenu, PerformanceRank, StandardColliders, Targets,
    VrchatTarget, VrmMeta, VrmTarget,
};

use crate::key::Key;
use crate::reference::{Owner, PartRef};

/// Names besides the shown one, such as `mmd-en` for the English name in a PMX file.
pub type Names = BTreeMap<Key, String>;

/// A model with one body and any number of outfits, as kept in an `.rk3d` file.
#[derive(Clone, Debug, PartialEq)]
pub struct Document {
    pub info: ModelInfo,
    pub poses: BTreeMap<Key, Pose>,
    pub approvals: Vec<Approval>,
    pub animations: BTreeMap<Key, Animation>,
    pub targets: Targets,
    pub body: Body,
    pub outfits: BTreeMap<Key, Outfit>,
}

impl Document {
    /// A document with an empty body.
    #[must_use]
    pub fn new(info: ModelInfo) -> Document {
        Document {
            info,
            poses: BTreeMap::new(),
            approvals: Vec::new(),
            animations: BTreeMap::new(),
            targets: Targets::default(),
            body: Body::default(),
            outfits: BTreeMap::new(),
        }
    }

    #[must_use]
    pub fn part(&self, part: &PartRef) -> Option<&Part> {
        self.parts_of(&part.owner)?
            .get(&part.part)
            .map(AsRef::as_ref)
    }

    pub fn part_mut(&mut self, part: &PartRef) -> Option<&mut Part> {
        self.parts_mut(&part.owner)?
            .get_mut(&part.part)
            .map(Arc::make_mut)
    }

    #[must_use]
    pub fn parts_of(&self, owner: &Owner) -> Option<&BTreeMap<Key, Arc<Part>>> {
        match owner {
            Owner::Body => Some(&self.body.parts),
            Owner::Outfit(outfit) => Some(&self.outfits.get(outfit)?.parts),
        }
    }

    pub(crate) fn parts_mut(&mut self, owner: &Owner) -> Option<&mut BTreeMap<Key, Arc<Part>>> {
        match owner {
            Owner::Body => Some(&mut self.body.parts),
            Owner::Outfit(outfit) => Some(&mut self.outfits.get_mut(outfit)?.parts),
        }
    }

    pub(crate) fn insert_part(&mut self, place: &PartRef, part: Arc<Part>) {
        if let Some(parts) = self.parts_mut(&place.owner) {
            parts.insert(place.part.clone(), part);
        }
    }

    /// These parts and every part they require, however far away.
    #[must_use]
    pub fn with_requirements(&self, parts: impl IntoIterator<Item = PartRef>) -> BTreeSet<PartRef> {
        let mut found = BTreeSet::new();
        let mut waiting: Vec<PartRef> = parts.into_iter().collect();
        while let Some(place) = waiting.pop() {
            if let Some(part) = self.part(&place)
                && found.insert(place)
            {
                waiting.extend(part.definition.requires.iter().cloned());
            }
        }
        found
    }

    #[must_use]
    pub fn materials_of(&self, owner: &Owner) -> Option<&Materials> {
        match owner {
            Owner::Body => Some(&self.body.materials),
            Owner::Outfit(outfit) => Some(&self.outfits.get(outfit)?.materials),
        }
    }

    pub(crate) fn materials_mut(&mut self, owner: &Owner) -> Option<&mut Materials> {
        match owner {
            Owner::Body => Some(&mut self.body.materials),
            Owner::Outfit(outfit) => Some(&mut self.outfits.get_mut(outfit)?.materials),
        }
    }

    /// The body, then every outfit in the order of its key.
    pub fn owners(&self) -> impl Iterator<Item = Owner> + '_ {
        std::iter::once(Owner::Body).chain(self.outfits.keys().cloned().map(Owner::Outfit))
    }

    /// Every part of the file, worn or not.
    pub fn parts(&self) -> impl Iterator<Item = (PartRef, &Part)> + '_ {
        self.body
            .parts
            .iter()
            .map(|(key, part)| (PartRef::new(Owner::Body, key.clone()), part.as_ref()))
            .chain(self.outfits.iter().flat_map(|(outfit, held)| {
                held.parts.iter().map(move |(key, part)| {
                    (
                        PartRef::new(Owner::Outfit(outfit.clone()), key.clone()),
                        part.as_ref(),
                    )
                })
            }))
    }
}
