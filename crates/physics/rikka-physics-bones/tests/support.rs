use std::sync::Arc;

use rikka_humanoid::Anatomy;
use rikka_mmd::PmxImporter;
use rikka_model_core::glam::{Mat4, Vec3};
use rikka_model_core::{Import, Instance, Model, Node, NodeId, Registry, Transform};
use rikka_physics_bones::{BoneDynamics, BoneRig, Environment};
use rikka_physics_tailor::Wind;
use rikka_vrm::VrmImporter;

pub(crate) const RATE: f32 = 60.0;
pub(crate) const GRAVITY: Vec3 = Vec3::new(0.0, -7.84, 0.0);

const MIKU: &[u8] = include_bytes!("../../../model/rikka-mmd/assets/mmd/miku.pmx");
const AVATAR: &[u8] = include_bytes!("../../../model/rikka-vrm/assets/avatar.vrm");

fn read(bytes: &[u8], name: &str) -> Model {
    Import::named_bytes(
        name,
        bytes.to_vec(),
        Arc::new(
            Registry::new()
                .with_importer(PmxImporter)
                .with_importer(VrmImporter),
        ),
    )
    .run()
    .unwrap_or_else(|error| panic!("{name} cannot be read: {error}"))
}

pub(crate) fn miku() -> Arc<Model> {
    Arc::new(read(MIKU, "miku.pmx"))
}

pub(crate) fn avatar() -> Arc<Model> {
    Arc::new(read(AVATAR, "avatar.vrm"))
}

pub(crate) fn rig_of(model: &Model) -> Arc<BoneRig> {
    Arc::new(BoneRig::from_model(model, &Anatomy::recognize(model)))
}

pub(crate) fn node(name: &str, parent: Option<NodeId>, translation: Vec3) -> Node {
    let mut node = Node::new(name).transform(Transform::from_translation(translation));
    node.parent = parent;
    node
}

pub(crate) struct Run {
    pub instance: Instance,
    pub dynamics: BoneDynamics,
    pub clock: f64,
    pub gravity: Vec3,
}

impl Run {
    pub(crate) fn new(model: Arc<Model>) -> Run {
        let rig = rig_of(&model);
        let mut instance = Instance::new(model);
        let mut dynamics = BoneDynamics::new(rig, RATE).expect("a bone simulation");
        dynamics.reset(&mut instance).expect("a reset");
        Run {
            instance,
            dynamics,
            clock: 0.0,
            gravity: GRAVITY,
        }
    }

    pub(crate) fn step(&mut self, held: &[NodeId]) {
        self.instance.refresh();
        self.clock += f64::from(RATE).recip();
        self.dynamics
            .step(
                &mut self.instance,
                &Environment {
                    gravity: self.gravity,
                    wind: Wind::CALM,
                    clock: self.clock,
                    held,
                },
            )
            .expect("a bone step");
    }

    pub(crate) fn steps(&mut self, count: usize) {
        for _ in 0..count {
            self.step(&[]);
        }
    }

    pub(crate) fn move_to(&mut self, at: Vec3) {
        self.instance.set_transform(Mat4::from_translation(at));
    }

    pub(crate) fn shown(&self, node: NodeId) -> Vec3 {
        (self.instance.transform() * self.instance.world(node))
            .w_axis
            .truncate()
    }

    pub(crate) fn animated(&self, node: NodeId) -> Vec3 {
        (self.instance.transform() * self.instance.animated_worlds()[node.index()])
            .w_axis
            .truncate()
    }

    pub(crate) fn largest_lag(&self) -> f32 {
        self.dynamics
            .rig()
            .driven_nodes()
            .iter()
            .map(|node| self.shown(*node).distance(self.animated(*node)))
            .fold(0.0, f32::max)
    }
}
