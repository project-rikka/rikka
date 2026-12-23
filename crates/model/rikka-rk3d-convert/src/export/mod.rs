mod animation;
mod bake;
mod material;
pub(crate) mod mesh;
mod pmx;
mod rig;
mod shapes;
mod spring;
mod unity;
mod vrm;

use std::collections::{BTreeMap, BTreeSet};

use rikka_model_core::{
    Image, ImageId, MaterialId, Model, ModelBuilder, Node, NodeId, Skin, SkinId, Warning,
};
use rikka_rk3d::{
    Document, ElementRef, Key, ModelKind, Notice, PartRef, PoseRole, Resolved, RestPose, Rule,
};
use rustc_hash::FxHashMap;

use crate::error::{Error, Result};
use mesh::Shown;
pub(crate) use pmx::{ENGLISH, MORE_UVS, panel_of};
use rig::Rig;
pub use unity::{UnityContents, UnityNeed, UnityPackage, to_unity_package};

const ARMATURE: &str = "Armature";

/// The name models read from `.rk3d` files carry as their importer.
pub const IMPORTER: &str = "RK3D";

/// What a model is made for. It decides the pose at rest, the kind of rig and how much detail
/// the meshes keep.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Purpose {
    /// To be shown, with whatever rig suits the document.
    View,
    Vrm,
    Mmd,
    /// FBX or glTF for a game engine, with every influence and UV map.
    Engine,
    /// FBX for Unity, whose avatars have their bones and meshes side by side.
    Unity,
}

impl Purpose {
    pub(crate) fn is_detailed(self) -> bool {
        matches!(self, Self::Engine | Self::Unity)
    }
}

/// Turns what one outfit shows into a model. What the model cannot hold is in its warnings.
pub fn to_model(document: &Document, outfit: Option<&Key>, purpose: Purpose) -> Result<Model> {
    to_model_without(document, outfit, &BTreeSet::new(), purpose)
}

/// Like [`to_model`], with some optional parts taken off.
pub fn to_model_without(
    document: &Document,
    outfit: Option<&Key>,
    taken_off: &BTreeSet<PartRef>,
    purpose: Purpose,
) -> Result<Model> {
    let resolved = document.resolve_without(outfit, taken_off)?;
    let built = Scene::new(document, resolved, purpose, Cuts::default())?.build()?;
    Ok(built.model)
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Cuts {
    pub(crate) removed: BTreeMap<PartRef, Vec<u32>>,
    pub(crate) cells: BTreeMap<PartRef, FxHashMap<u32, u32>>,
}

pub(crate) struct Built {
    pub(crate) model: Model,
    pub(crate) rig: BTreeMap<ElementRef, NodeId>,
    pub(crate) parts: BTreeMap<PartRef, Shown>,
    pub(crate) materials: BTreeMap<ElementRef, MaterialId>,
    pub(crate) expressions: BTreeMap<Key, Vec<(PartRef, u32)>>,
    pub(crate) resolved: Resolved,
}

pub(crate) struct Scene<'a> {
    document: &'a Document,
    resolved: Resolved,
    purpose: Purpose,
    cuts: Cuts,
    is_mmd: bool,
    rig: Rig<'a>,
    builder: ModelBuilder,
    root: NodeId,
    bones: Vec<NodeId>,
    shown: BTreeMap<PartRef, Shown>,
    materials: BTreeMap<ElementRef, MaterialId>,
    images: FxHashMap<ElementRef, ImageId>,
    thumbnail: Option<ImageId>,
    warnings: Vec<Warning>,
}

impl<'a> Scene<'a> {
    pub(crate) fn new(
        document: &'a Document,
        resolved: Resolved,
        purpose: Purpose,
        cuts: Cuts,
    ) -> Result<Scene<'a>> {
        let mut warnings = Vec::new();
        for notice in &resolved.notices {
            match notice {
                Notice::MissingRequirement { part, required } if purpose != Purpose::View => {
                    return Err(Error::MissingRequirement {
                        part: part.clone(),
                        required: required.clone(),
                    });
                }
                Notice::CoversNothing { .. } => {}
                notice => warnings.push(Warning::Repaired(notice.to_string())),
            }
        }
        let is_mmd = match purpose {
            Purpose::Mmd => true,
            Purpose::View => moves_like_mmd(document),
            Purpose::Vrm | Purpose::Engine | Purpose::Unity => false,
        };
        let role = match purpose {
            Purpose::Vrm => Some((PoseRole::TPose, RestPose::T)),
            Purpose::Mmd => Some((PoseRole::APose, RestPose::A)),
            Purpose::View | Purpose::Engine | Purpose::Unity => None,
        };
        let rest = document.body.skeleton.rest_pose;
        let pose = role
            .filter(|(_, wanted)| *wanted != rest)
            .and_then(|(role, _)| document.poses.values().find(|pose| pose.role == Some(role)));
        let is_character = document.info.kind == ModelKind::Character;
        if purpose == Purpose::Vrm && rest != RestPose::T && pose.is_none() && is_character {
            return Err(Error::NoTPose);
        }
        if purpose == Purpose::Mmd && rest != RestPose::A && pose.is_none() && is_character {
            warnings.push(Warning::Unsupported(
                "the model has no A-pose, so motions made for MMD will not fit its arms".to_owned(),
            ));
        }
        let mut rig = Rig::new(document, &resolved);
        let is_baked = matches!(purpose, Purpose::Vrm | Purpose::Mmd);
        rig.pose(pose, &resolved.shapes, is_baked);
        if is_mmd {
            rig.straighten();
        }
        let root = Node::new(match purpose {
            Purpose::Unity => ARMATURE.to_owned(),
            _ => document.info.name.clone(),
        });
        let mut builder = ModelBuilder::new()
            .importer(IMPORTER)
            .generator(document.info.name.clone());
        let root = builder.add_node(root);
        Ok(Scene {
            document,
            resolved,
            purpose,
            cuts,
            is_mmd,
            rig,
            builder,
            root,
            bones: Vec::new(),
            shown: BTreeMap::new(),
            materials: BTreeMap::new(),
            images: FxHashMap::default(),
            thumbnail: None,
            warnings,
        })
    }

    pub(crate) fn build(mut self) -> Result<Built> {
        self.add_bones();
        self.add_materials();
        let mut expressions = BTreeMap::new();
        match self.is_mmd {
            true => self.add_mmd()?,
            false => {
                let skin = self.add_skin();
                self.add_meshes(skin);
                if self.purpose.is_detailed() {
                    expressions = self.add_expression_shapes();
                }
                if self.purpose != Purpose::Unity {
                    self.add_vrm();
                }
            }
        }
        self.add_animations();
        self.lift();
        for warning in self.warnings {
            self.builder.warn(warning);
        }
        let rig = (0..self.rig.len())
            .map(|index| (self.rig.place(index).clone(), self.bones[index]))
            .collect();
        Ok(Built {
            model: self.builder.finish()?,
            rig,
            parts: self.shown,
            materials: self.materials,
            expressions,
            resolved: self.resolved,
        })
    }

    fn lose(&mut self, what: impl Into<String>) {
        let warning = Warning::Unsupported(what.into());
        if !self.warnings.contains(&warning) {
            self.warnings.push(warning);
        }
    }

    fn add_bones(&mut self) {
        for index in 0..self.rig.len() {
            let parent = match self.rig.parent(index) {
                Some(parent) => self.bones[parent],
                None => self.root,
            };
            let mut node =
                Node::new(self.rig.bone(index).name.clone()).transform(self.rig.local(index));
            node.parent = Some(parent);
            self.bones.push(self.builder.add_node(node));
        }
    }

    fn add_skin(&mut self) -> Option<SkinId> {
        (!self.bones.is_empty()).then(|| {
            self.builder.add_skin(Skin {
                joints: self.bones.clone(),
                inverse_bind: (0..self.rig.len())
                    .map(|index| self.rig.rest(index).inverse())
                    .collect(),
                skeleton: Some(self.root),
                ..Skin::new(self.document.info.name.clone())
            })
        })
    }

    fn bone(&self, bone: &ElementRef) -> Option<NodeId> {
        self.rig.index(bone).map(|index| self.bones[index])
    }

    fn lift(&mut self) {
        let height = self.resolved.floor_offset;
        if height != 0.0 {
            let root = &mut self.builder.model_mut().nodes[self.root.index()];
            root.transform.translation.y += height;
        }
    }

    fn add_image(
        &mut self,
        held: &mut FxHashMap<ElementRef, ImageId>,
        image: &ElementRef,
    ) -> Option<ImageId> {
        if let Some(&id) = held.get(image) {
            return Some(id);
        }
        let rikka_rk3d::Scope::Owner(owner) = &image.scope else {
            return None;
        };
        let source = self.document.materials_of(owner)?.images.get(&image.key)?;
        let extension = source.format.extension();
        let stem = match source.name.is_empty() {
            true => image.key.as_str(),
            false => source.name.as_str(),
        };
        let taken = |name: &str| {
            held.values()
                .any(|id| self.builder.model().images[id.index()].name == name)
        };
        let mut name = with_extension(stem, extension);
        if taken(&name) {
            name = with_extension(&format!("{}-{}", owner.as_str(), image.key), extension);
        }
        let id = self
            .builder
            .add_image(Image::new(name, std::sync::Arc::clone(&source.bytes)));
        held.insert(image.clone(), id);
        Some(id)
    }
}

fn with_extension(name: &str, extension: &str) -> String {
    match rikka_model_core::path::has_extension(name, &[extension]) {
        true => name.to_owned(),
        false => format!("{name}.{extension}"),
    }
}

fn moves_like_mmd(document: &Document) -> bool {
    document.targets.mmd.is_some()
        && document
            .body
            .skeleton
            .constraints
            .iter()
            .chain(
                document
                    .parts()
                    .flat_map(|(_, part)| &part.definition.constraints),
            )
            .any(|constraint| matches!(constraint.rule, Rule::Ik { .. } | Rule::Grant { .. }))
}
