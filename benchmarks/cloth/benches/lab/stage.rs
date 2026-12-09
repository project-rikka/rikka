use std::path::Path;
use std::sync::Arc;

use glam::{Mat4, Quat, Vec3};
use rikka_humanoid::Anatomy;
use rikka_mmd::{PmxImporter, Puppet, Vmd, VmdImporter};
use rikka_model_core::{HumanBone, Import, Instance, Model, NodeId, Registry};

const STAND: f32 = 0.5;
const SIT_DOWN: f32 = 1.0;
const SEAT_LEAN: f32 = 0.3;
const THIGH_LIFT: f32 = 2.35;
const KNEE_FOLD: f32 = 2.6;
const TURN_SPAN: f32 = 3.0;
const TURN_SWING: f32 = 1.2;
const TURN_RATE: f32 = 6.0;
const FADE: f32 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Scenario {
    Still,
    Motion,
    Sit,
    Turn,
}

impl Scenario {
    pub(crate) fn parse(name: &str) -> Option<Scenario> {
        Some(match name {
            "still" => Scenario::Still,
            "motion" => Scenario::Motion,
            "sit" => Scenario::Sit,
            "turn" => Scenario::Turn,
            _ => return None,
        })
    }
}

pub(crate) struct Stage {
    pub(crate) model: Arc<Model>,
    pub(crate) anatomy: Anatomy,
    pub(crate) instance: Instance,
    scenario: Scenario,
    motion_span: f32,
    centre: Option<NodeId>,
    spine: Option<NodeId>,
    thighs: [Option<NodeId>; 2],
    shins: [Option<NodeId>; 2],
    feet: [Option<NodeId>; 2],
    seat_drop: f32,
    rest_worlds: Vec<Mat4>,
}

impl Stage {
    pub(crate) fn load(model: &Path, motion: Option<&Path>, scenario: Scenario) -> Stage {
        let registry = Arc::new(
            Registry::new()
                .with_importer(PmxImporter)
                .with_importer(VmdImporter),
        );
        let mut model = Import::open(model, Arc::clone(&registry))
            .run()
            .expect("the model imports");
        let mut motion_span = 0.0;
        if let Some(path) = motion {
            let motion = Import::open(path, registry)
                .run()
                .expect("the motion imports");
            let animation = motion
                .extensions
                .get::<Vmd>()
                .expect("a VMD motion")
                .animation(&model);
            motion_span = animation.duration();
            model.animations.push(animation);
        }
        let model = Arc::new(model);
        let anatomy = Anatomy::recognize(&model);
        let mut instance = Instance::new(Arc::clone(&model));
        if scenario == Scenario::Motion {
            let animation = model
                .animations
                .len()
                .checked_sub(1)
                .and_then(|last| model.animation_id(last))
                .expect("the motion scenario needs --motion");
            instance.play(animation);
        }
        let hips = anatomy.node(HumanBone::Hips);
        let spine = anatomy.node(HumanBone::Spine);
        let centre = hips
            .zip(spine)
            .and_then(|(hips, spine)| common_ancestor(&model, hips, spine));
        if scenario == Scenario::Sit
            && let Some(puppet) = instance.rig_as_mut::<Puppet>()
        {
            for bone in 0..model.nodes.len() {
                puppet.set_reaching(bone, false);
            }
        }
        let mut stage = Stage {
            rest_worlds: model.world_transforms(),
            thighs: [HumanBone::LeftUpperLeg, HumanBone::RightUpperLeg]
                .map(|bone| anatomy.node(bone)),
            shins: [HumanBone::LeftLowerLeg, HumanBone::RightLowerLeg]
                .map(|bone| anatomy.node(bone)),
            feet: [HumanBone::LeftFoot, HumanBone::RightFoot].map(|bone| anatomy.node(bone)),
            anatomy,
            instance,
            scenario,
            motion_span,
            centre,
            spine,
            seat_drop: 0.0,
            model,
        };
        if scenario == Scenario::Sit {
            let standing = stage.lowest_foot();
            stage.seat(1.0);
            stage.seat_drop = stage.lowest_foot() - standing;
        }
        stage
    }

    fn lowest_foot(&self) -> f32 {
        self.feet
            .iter()
            .flatten()
            .map(|foot| self.instance.world(*foot).w_axis.y)
            .fold(f32::MAX, f32::min)
    }

    fn seat(&mut self, share: f32) {
        let model = Arc::clone(&self.model);
        self.instance.pose_mut().reset(&model);
        let forward = self.anatomy.forward();
        let side = Vec3::Y.cross(forward).normalize_or_zero();
        if let Some(centre) = self.centre {
            self.shift(centre, Vec3::NEG_Y * self.seat_drop * share);
        }
        if let Some(spine) = self.spine {
            self.turn(spine, Quat::from_axis_angle(side, SEAT_LEAN * share));
        }
        for thigh in self.thighs.into_iter().flatten() {
            self.turn(thigh, Quat::from_axis_angle(side, -THIGH_LIFT * share));
        }
        for shin in self.shins.into_iter().flatten() {
            self.turn(shin, Quat::from_axis_angle(side, KNEE_FOLD * share));
        }
        self.instance.refresh();
    }

    pub(crate) fn settles_after(&self) -> f32 {
        match self.scenario {
            Scenario::Still => 0.0,
            Scenario::Motion => self.motion_span,
            Scenario::Sit => STAND + SIT_DOWN,
            Scenario::Turn => TURN_SPAN,
        }
    }

    pub(crate) fn pose(&mut self, time: f32) {
        match self.scenario {
            Scenario::Still => self.instance.refresh(),
            Scenario::Motion => self.instance.seek(time.min(self.motion_span)),
            Scenario::Sit => {
                self.seat(smooth(((time - STAND) / SIT_DOWN).clamp(0.0, 1.0)));
            }
            Scenario::Turn => {
                let moving = time.min(TURN_SPAN);
                let fade = smooth((moving / FADE).min(1.0))
                    * smooth(((TURN_SPAN - moving) / FADE).clamp(0.0, 1.0));
                let angle = TURN_SWING * fade * (TURN_RATE * moving).sin();
                self.instance.set_transform(Mat4::from_rotation_y(angle));
                self.instance.refresh();
            }
        }
    }

    fn shift(&mut self, node: NodeId, by: Vec3) {
        let parent = self.model.nodes[node.index()]
            .parent
            .map_or(Mat4::IDENTITY, |parent| self.rest_worlds[parent.index()]);
        let local = parent.inverse().transform_vector3(by);
        if let Some(transform) = self.instance.pose_mut().local_mut(node) {
            transform.translation += local;
        }
    }

    fn turn(&mut self, node: NodeId, by: Quat) {
        let (_, world, _) = self.rest_worlds[node.index()].to_scale_rotation_translation();
        let local = world.inverse() * by * world;
        if let Some(transform) = self.instance.pose_mut().local_mut(node) {
            transform.rotation = (transform.rotation * local).normalize();
        }
    }
}

fn smooth(share: f32) -> f32 {
    share * share * (3.0 - 2.0 * share)
}

fn common_ancestor(model: &Model, one: NodeId, two: NodeId) -> Option<NodeId> {
    let lineage = |mut node: NodeId| {
        let mut chain = vec![node];
        while let Some(parent) = model.nodes[node.index()].parent {
            chain.push(parent);
            node = parent;
        }
        chain
    };
    let others = lineage(two);
    lineage(one)
        .into_iter()
        .find(|node| *node != one && others.contains(node))
}
