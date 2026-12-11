use std::sync::Arc;

use rikka_model_core::glam::Mat4;
use rikka_model_core::{Instance, Model, NodeId, SkinId};

pub trait Posing {
    fn model(&self) -> &Model;
    fn transform(&self) -> Mat4;
    fn world(&self, node: NodeId) -> Mat4;
    fn joints(&self, skin: SkinId) -> &[Mat4];
    fn morphs(&self, node: NodeId) -> &[f32];
}

impl Posing for Instance {
    fn model(&self) -> &Model {
        Instance::model(self)
    }

    fn transform(&self) -> Mat4 {
        Instance::transform(self)
    }

    fn world(&self, node: NodeId) -> Mat4 {
        Instance::world(self, node)
    }

    fn joints(&self, skin: SkinId) -> &[Mat4] {
        Instance::joints(self, skin)
    }

    fn morphs(&self, node: NodeId) -> &[f32] {
        self.morph_weights(node)
    }
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    model: Arc<Model>,
    transform: Mat4,
    worlds: Vec<Mat4>,
    joints: Vec<Vec<Mat4>>,
    morphs: Vec<Vec<f32>>,
}

impl Snapshot {
    #[must_use]
    pub fn of(instance: &Instance) -> Snapshot {
        let model = Arc::clone(instance.model());
        let joints = (0..model.skins.len())
            .map(|skin| instance.joints(SkinId(skin as u32)).to_vec())
            .collect();
        let morphs = (0..model.nodes.len())
            .map(|node| instance.morph_weights(NodeId(node as u32)).to_vec())
            .collect();
        Snapshot {
            transform: instance.transform(),
            worlds: instance.worlds().to_vec(),
            joints,
            morphs,
            model,
        }
    }
}

impl Posing for Snapshot {
    fn model(&self) -> &Model {
        &self.model
    }

    fn transform(&self) -> Mat4 {
        self.transform
    }

    fn world(&self, node: NodeId) -> Mat4 {
        self.worlds
            .get(node.index())
            .copied()
            .unwrap_or(Mat4::IDENTITY)
    }

    fn joints(&self, skin: SkinId) -> &[Mat4] {
        self.joints.get(skin.index()).map_or(&[], Vec::as_slice)
    }

    fn morphs(&self, node: NodeId) -> &[f32] {
        self.morphs.get(node.index()).map_or(&[], Vec::as_slice)
    }
}

#[derive(Debug)]
pub struct RestPose<'a> {
    model: &'a Model,
    worlds: Vec<Mat4>,
    joints: Vec<Vec<Mat4>>,
}

impl<'a> RestPose<'a> {
    #[must_use]
    pub fn new(model: &'a Model) -> RestPose<'a> {
        let worlds = model.world_transforms();
        let joints = model
            .skins
            .iter()
            .map(|skin| {
                skin.joints
                    .iter()
                    .zip(&skin.inverse_bind)
                    .map(|(joint, bind)| {
                        worlds.get(joint.index()).copied().unwrap_or_default() * *bind
                    })
                    .collect()
            })
            .collect();
        RestPose {
            model,
            worlds,
            joints,
        }
    }
}

impl Posing for RestPose<'_> {
    fn model(&self) -> &Model {
        self.model
    }

    fn transform(&self) -> Mat4 {
        Mat4::IDENTITY
    }

    fn world(&self, node: NodeId) -> Mat4 {
        self.worlds
            .get(node.index())
            .copied()
            .unwrap_or(Mat4::IDENTITY)
    }

    fn joints(&self, skin: SkinId) -> &[Mat4] {
        self.joints.get(skin.index()).map_or(&[], Vec::as_slice)
    }

    fn morphs(&self, _: NodeId) -> &[f32] {
        &[]
    }
}
