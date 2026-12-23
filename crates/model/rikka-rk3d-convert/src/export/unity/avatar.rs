use std::collections::BTreeMap;
use std::sync::Arc;

use rikka_fbx::FbxExporter;
use rikka_model_core::{Export, HumanBone, Humanoid, MaterialTextures, NodeId, Transform};
use rikka_rk3d::{ElementRef, Key, ModelKind, PoseRole, Resolved, RestPose, Scope};
use rikka_unity::{ModelObject, UnityGuid};
use rustc_hash::FxHashMap;

use super::assets::{Assets, Names, clean};
use super::descriptor::{Face, describe};
use super::dynamics::Dynamics;
use super::meta::{self, ModelMeta, Resting};
use super::prefab::Prefab;
use super::{UnityNeed, rank};
use crate::error::Result;
use crate::export::{Built, Cuts, Purpose, Scene};
use crate::unity_axes::{point, rotation};

const PERCENT: f32 = 100.0;
const BODY: &str = "Body";

pub(super) struct Avatar {
    pub(super) built: Built,
    pub(super) humanoid: Humanoid,
    pub(super) paths: Vec<String>,
    pub(super) model: UnityGuid,
    pub(super) face: Option<Face>,
}

pub(super) fn mirrored(transform: Transform) -> Transform {
    Transform {
        translation: point(transform.translation),
        rotation: rotation(transform.rotation).normalize(),
        scale: transform.scale,
    }
}

impl Avatar {
    pub(super) fn new(
        assets: &mut Assets<'_>,
        resolved: Resolved,
        cuts: Cuts,
        what: &str,
        stem: &str,
    ) -> Result<Avatar> {
        let scene = Scene::new(assets.document, resolved, Purpose::Unity, cuts)?;
        let mut built = scene.build()?;
        assets.warnings.append(&mut built.model.warnings);
        let face = Face::plan(assets, &mut built);
        rename(&mut built);
        let mut materials = Vec::new();
        for (place, id) in &built.materials {
            if let Some((name, guid)) = assets.material(place) {
                built.model.materials[id.index()].name.clone_from(&name);
                materials.push((name, guid));
            }
        }
        let model = &mut built.model;
        for material in &mut model.materials {
            material.textures = MaterialTextures::default();
        }
        model.textures.clear();
        model.images.clear();

        let mut paths = vec![String::new(); model.nodes.len()];
        for node in model.order() {
            let above = model
                .node(node)
                .parent
                .map(|parent| paths[parent.index()].as_str());
            let path = format!("{}/{}", above.unwrap_or_default(), model.node(node).name);
            paths[node.index()] = path;
        }
        let mut humanoid = Humanoid::default();
        for bone in &assets.document.body.skeleton.bones {
            let node = built.rig.get(&ElementRef::body(bone.key.clone())).copied();
            if let (Some(human), Some(node)) = (bone.human, node) {
                humanoid.set_bone(human, Some(node));
            }
        }
        let guid = assets.guid("model", what);
        let avatar = Avatar {
            built,
            humanoid,
            paths,
            model: guid,
            face,
        };
        let file = format!("Models/{stem}.fbx");
        let exported = Export::with_exporter(&avatar.built.model, Arc::new(FbxExporter::binary()))
            .to_bytes(format!("{stem}.fbx"))?;
        assets.warnings.extend(exported.warnings);
        let meta = avatar.meta(assets, stem, &materials);
        assets.add(guid, &file, meta, exported.bytes);
        Ok(avatar)
    }

    fn meta(
        &self,
        assets: &mut Assets<'_>,
        stem: &str,
        materials: &[(String, UnityGuid)],
    ) -> String {
        let model = &self.built.model;
        let document = assets.document;
        let is_character = document.info.kind == ModelKind::Character;
        let missing: Vec<&str> = self.humanoid.missing().map(HumanBone::name).collect();
        let is_humanoid = is_character && missing.is_empty();
        if is_character && !is_humanoid {
            assets.lose(format!(
                "Unity needs a whole humanoid, and these bones are not there: {}",
                missing.join(", ")
            ));
        }
        let pose = match document.body.skeleton.rest_pose {
            RestPose::T => None,
            _ => document
                .poses
                .values()
                .find(|pose| pose.role == Some(PoseRole::TPose)),
        };
        if is_humanoid && pose.is_none() && document.body.skeleton.rest_pose != RestPose::T {
            assets.lose("the model has no T-pose, so motions will bend its arms wrongly in Unity");
        }
        let mut stands: FxHashMap<NodeId, Transform> = FxHashMap::default();
        for (bone, held) in pose.into_iter().flat_map(|pose| &pose.bones) {
            let place = bone.resolved(&Scope::Owner(rikka_rk3d::Owner::Body));
            if let Some(&node) = self.built.rig.get(&place) {
                stands.insert(
                    node,
                    Transform {
                        translation: held.translation,
                        rotation: held.rotation,
                        scale: held.scale,
                    },
                );
            }
        }
        let name = |node: NodeId| model.node(node).name.as_str();
        let skeleton = model
            .order()
            .into_iter()
            .map(|node| Resting {
                name: name(node),
                parent: model.node(node).parent.map(name),
                local: mirrored(
                    stands
                        .get(&node)
                        .copied()
                        .unwrap_or(model.node(node).transform),
                ),
            })
            .collect();
        let human = match is_humanoid {
            true => self
                .humanoid
                .bones()
                .map(|(bone, node)| (bone, name(node)))
                .collect(),
            false => Vec::new(),
        };
        meta::model(&ModelMeta {
            guid: self.model,
            stem,
            materials: materials
                .iter()
                .map(|(name, guid)| (name.as_str(), *guid))
                .collect(),
            human,
            skeleton,
            has_morph_normals: model
                .meshes
                .iter()
                .flat_map(|mesh| &mesh.morph_targets)
                .any(|target| {
                    target
                        .normals
                        .iter()
                        .any(|normal| normal.length_squared() > 0.0)
                }),
        })
    }

    pub(super) fn path(&self, node: NodeId) -> &str {
        &self.paths[node.index()]
    }

    pub(super) fn renderer(&self, node: NodeId) -> ModelObject {
        let held = self.built.model.node(node);
        let has_morphs = held
            .mesh
            .is_some_and(|mesh| !self.built.model.mesh(mesh).morph_targets.is_empty());
        match held.skin.is_some() || has_morphs {
            true => ModelObject::SkinnedMeshRenderer,
            false => ModelObject::MeshRenderer,
        }
    }

    pub(super) fn morph_name(&self, node: NodeId, morph: u32) -> Option<&str> {
        let model = &self.built.model;
        let mesh = model.mesh(model.node(node).mesh?);
        Some(&mesh.morph_targets.get(morph as usize)?.name)
    }

    pub(super) fn prefab(&self, assets: &Assets<'_>, what: &str) -> Prefab {
        let mut prefab = Prefab::new(assets.seed("prefab", what), self.model);
        for shown in self.built.parts.values() {
            let weights = &self.built.model.node(shown.node).morph_weights;
            for (index, &weight) in weights.iter().enumerate().filter(|(_, held)| **held != 0.0) {
                prefab.change(
                    self.renderer(shown.node),
                    self.path(shown.node),
                    format!("m_BlendShapeWeights.Array.data[{index}]"),
                    weight * PERCENT,
                );
            }
        }
        prefab
    }
}

fn rename(built: &mut Built) {
    let mut names = Names::default();
    let model = &mut built.model;
    for node in &mut model.nodes {
        node.name = names.unique(&node.name, "Node");
        if let Some(mesh) = node.mesh {
            model.meshes[mesh.index()].name.clone_from(&node.name);
        }
    }
    for mesh in &mut model.meshes {
        let mut taken: BTreeMap<String, u32> = BTreeMap::new();
        for target in &mut mesh.morph_targets {
            let count = taken.entry(target.name.clone()).or_default();
            *count += 1;
            if *count > 1 {
                target.name = format!("{}_{count}", target.name);
            }
        }
    }
}

pub(super) fn stem_of(assets: &mut Assets<'_>, outfit: &str) -> String {
    let wanted = format!("{}_{}", assets.folder, clean(outfit));
    assets.files.unique(&wanted, "Avatar")
}

pub(super) fn write_outfit(assets: &mut Assets<'_>, outfit: Option<&Key>) -> Result<()> {
    let document = assets.document;
    let resolved = document.resolve(outfit)?;
    let name = match outfit.and_then(|key| document.outfits.get_key_value(key)) {
        Some((key, held)) if held.definition.name.is_empty() => key.as_str(),
        Some((_, held)) => &held.definition.name,
        None => BODY,
    };
    let what = outfit.map_or_else(|| "body".to_owned(), |key| format!("outfit {key}"));
    let stem = stem_of(assets, name);
    let avatar = Avatar::new(assets, resolved, Cuts::default(), &what, &stem)?;
    let mut prefab = avatar.prefab(assets, &what);
    if document.info.kind == ModelKind::Character {
        assets.needs.insert(UnityNeed::VrchatSdk);
        describe(assets, &avatar, &mut prefab);
        let mut dynamics = Dynamics::new(&avatar);
        dynamics.write(assets, &mut prefab);
        rank::check(assets, &avatar, &dynamics.counts, name);
    }
    finish(assets, prefab, &what, &stem);
    Ok(())
}

pub(super) fn finish(assets: &mut Assets<'_>, prefab: Prefab, what: &str, stem: &str) {
    let guid = assets.guid("prefab", what);
    let text = prefab.finish(stem);
    assets.add(
        guid,
        &format!("{stem}.prefab"),
        meta::prefab(guid),
        text.into_bytes(),
    );
}
