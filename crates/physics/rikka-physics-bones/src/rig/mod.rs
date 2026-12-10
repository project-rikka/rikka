mod pmx;
mod rigid;
mod skin;
mod springs;
mod swings;

use glam::Vec3;
use rikka_humanoid::Anatomy;
use rikka_mmd::Pmx;
use rikka_model_core::{Model, NodeId};
use rikka_vrm::Vrm;

pub(crate) use rigid::{FLOOR_GROUP, PartMotion, PartShape, RigidRig, Span};
pub(crate) use springs::{ColliderShape, SpringLink, SpringRig};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RigSource {
    Empty,
    PmxBodies,
    VrmSprings,
    Swings,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RigCounts {
    pub bodies: usize,
    pub joints: usize,
    pub chains: usize,
    pub bones: usize,
}

#[derive(Clone, Debug)]
pub(crate) enum Engine {
    Empty,
    Rigid(RigidRig),
    Springs(SpringRig),
}

#[derive(Clone, Debug)]
pub struct BoneRig {
    source: RigSource,
    engine: Engine,
    driven: Vec<NodeId>,
}

impl BoneRig {
    #[must_use]
    pub fn from_model(model: &Model, anatomy: &Anatomy) -> BoneRig {
        let rest = model.world_transforms();
        let pmx = model
            .extensions
            .get::<Pmx>()
            .map(|pmx| pmx::rig(pmx).attach(&rest))
            .filter(|rig| !rig.parts.is_empty());
        if let Some(rig) = pmx {
            return BoneRig::new(RigSource::PmxBodies, Engine::Rigid(rig));
        }
        let springs = model
            .extensions
            .get::<Vrm>()
            .map(|vrm| springs::rig(model, vrm, &rest))
            .filter(|rig| !rig.chains.is_empty());
        if let Some(rig) = springs {
            return BoneRig::new(RigSource::VrmSprings, Engine::Springs(rig));
        }
        let swings = swings::rig(model, anatomy, &rest).attach(&rest);
        match swings.parts.is_empty() {
            true => BoneRig::new(RigSource::Empty, Engine::Empty),
            false => BoneRig::new(RigSource::Swings, Engine::Rigid(swings)),
        }
    }

    fn new(source: RigSource, engine: Engine) -> BoneRig {
        let mut driven: Vec<NodeId> = match &engine {
            Engine::Empty => Vec::new(),
            Engine::Rigid(rig) => rig
                .parts
                .iter()
                .filter(|part| part.motion != PartMotion::Follow)
                .filter_map(|part| part.node)
                .collect(),
            Engine::Springs(rig) => rig
                .chains
                .iter()
                .flat_map(|chain| chain.links.iter().map(|link| link.head))
                .collect(),
        };
        driven.sort_unstable();
        driven.dedup();
        BoneRig {
            source,
            engine,
            driven,
        }
    }

    #[must_use]
    pub fn source(&self) -> RigSource {
        self.source
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.source == RigSource::Empty
    }

    #[must_use]
    pub fn counts(&self) -> RigCounts {
        let bones = self.driven.len();
        match &self.engine {
            Engine::Empty => RigCounts::default(),
            Engine::Rigid(rig) => RigCounts {
                bodies: rig.parts.len(),
                joints: rig.joints.len(),
                chains: 0,
                bones,
            },
            Engine::Springs(rig) => RigCounts {
                bodies: 0,
                joints: rig.chains.iter().map(|chain| chain.links.len()).sum(),
                chains: rig.chains.len(),
                bones,
            },
        }
    }

    #[must_use]
    pub fn driven_nodes(&self) -> &[NodeId] {
        &self.driven
    }

    #[must_use]
    pub fn drives(&self, node: NodeId) -> bool {
        self.driven.binary_search(&node).is_ok()
    }

    pub(crate) fn engine(&self) -> &Engine {
        &self.engine
    }
}

pub(crate) fn nearest_on_segment(start: Vec3, end: Vec3, point: Vec3) -> Vec3 {
    let span = end - start;
    let length = span.length_squared();
    if length <= f32::EPSILON {
        return start;
    }
    start + span * ((point - start).dot(span) / length).clamp(0.0, 1.0)
}
