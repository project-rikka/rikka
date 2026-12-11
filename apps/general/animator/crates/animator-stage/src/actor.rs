use std::sync::Arc;

use animator_body::{Body, Faces, HumanPose, MorphWeights, Worlds};
use animator_cast::{
    FigureId, Poser, Skeleton, TakePlayback, close_hands, frame_of, gaze, release, rest_pose,
};
use animator_cloth::{FigurePhysics, PhysicsMode};
use animator_hold::Holds;
use animator_look::Name;
use animator_motion::MotionBake;
use animator_wardrobe::Wardrobe;
use rikka_model::glam::{Mat4, Quat, Vec3};
use rikka_model::mmd::{FRAMES_PER_SECOND, Puppet};
use rikka_model::{HumanBone, Instance, MaterialId, NodeId, Transform};
use rikka_model_gpu::HeadRest;
use rikka_physics::FigureMotion;
use rikka_physics_bones::BoneRig;

use crate::holding::{GripPoint, Pinches};
use crate::pending::{Pending, PendingPose};
use crate::pour::CastMember;

#[derive(Clone, Debug, PartialEq)]
pub struct Projection {
    pub figure: FigureId,
    pub view_projection: Mat4,
    pub carry: Mat4,
    pub worlds: Vec<Mat4>,
    pub above: Vec<Mat4>,
    pub human: Option<Worlds>,
    pub grips: Vec<GripPoint>,
}

impl Projection {
    pub fn turn_above(&self, bone: usize) -> Quat {
        self.above.get(bone).map_or(Quat::IDENTITY, |above| {
            let (_, rotation, _) = above.to_scale_rotation_translation();
            rotation
        })
    }
}

#[derive(Debug, Default, PartialEq)]
enum Holding {
    #[default]
    Nothing,
    Bones(Vec<(NodeId, Transform)>),
    Human(Box<Previewed>),
}

#[derive(Debug, PartialEq)]
struct Previewed {
    pose: HumanPose,
    locals: Vec<Transform>,
}

pub(super) struct Actor {
    pub(super) id: FigureId,
    pub(super) name: String,
    pub(super) look_name: Name,
    pub(super) instance: Instance,
    pub(super) head: Option<HeadRest>,
    pub(super) skeleton: Arc<Skeleton>,
    pub(super) body: Option<Arc<Body>>,
    faces: Arc<Faces>,
    wardrobe: Arc<Wardrobe>,
    pub(super) hidden: Vec<MaterialId>,
    pub(super) pinches: Pinches,
    pub(super) playback: Option<Arc<TakePlayback>>,
    pub(super) rig: Arc<BoneRig>,
    pub(super) physics: FigurePhysics,
    pub(super) visible: bool,
    pub(super) rested: bool,
    holding: Holding,
    morphs: MorphWeights,
    human: Option<HumanPose>,
    estimated: bool,
}

impl Actor {
    pub(super) fn cast(member: CastMember, instance: Instance) -> Self {
        Self {
            id: member.id,
            look_name: Name::new(&member.name),
            name: member.name,
            instance,
            head: member.head,
            skeleton: member.skeleton,
            body: member.body,
            faces: member.faces,
            wardrobe: member.wardrobe,
            hidden: Vec::new(),
            pinches: member.pinches,
            playback: member.playback,
            rig: member.rig,
            physics: member.physics,
            visible: true,
            rested: false,
            holding: Holding::Nothing,
            morphs: MorphWeights::default(),
            human: None,
            estimated: false,
        }
    }

    pub(super) fn simulates_bones(&self) -> bool {
        self.physics.mode == PhysicsMode::Bones && !self.rig.is_empty()
    }

    pub(super) fn physics_off_at(&self, time: f32, held: &mut Vec<NodeId>) {
        held.clear();
        let Some(playback) = &self.playback else {
            return;
        };
        held.extend(
            playback
                .take()
                .physics_off_at(frame_of(time))
                .filter_map(|name| self.skeleton.named(name))
                .map(|bone| bone.node)
                .filter(|node| self.rig.drives(*node)),
        );
    }

    pub(super) fn holds(&self) -> Option<&Holds> {
        self.playback
            .as_ref()
            .map(|playback| playback.holds().as_ref())
    }

    pub(super) fn baking(&self) -> Option<(&MotionBake, bool)> {
        let motion_bake = self.playback.as_ref()?.motion_bake()?;
        (!motion_bake.is_complete()).then_some((motion_bake.as_ref(), self.estimated))
    }

    pub(super) fn is_estimated(&self) -> bool {
        self.estimated
    }

    pub(super) fn animate(&mut self, time: f32) -> bool {
        if self.playback.is_none() && self.rested {
            return false;
        }
        let performance = perform(
            self.playback.as_deref(),
            self.body.as_deref(),
            &self.morphs,
            &mut self.instance,
            time,
        );
        self.human = performance.human;
        self.visible = performance.visible;
        self.estimated = performance.estimated;
        self.dress(time);
        if performance.motion == FigureMotion::Resting {
            self.rested = self.holding == Holding::Nothing && self.morphs.is_empty();
        }
        match &self.holding {
            Holding::Nothing => {}
            Holding::Bones(bones) => {
                for (node, local) in bones {
                    self.instance.pose_mut().set_local(*node, *local);
                }
            }
            Holding::Human(previewed) => {
                if let Some(body) = &self.body {
                    write(&mut self.instance, body, &previewed.locals);
                    let pose = match &self.playback {
                        Some(playback) => close_hands(
                            playback.holds(),
                            body,
                            &mut self.instance,
                            time,
                            previewed.pose,
                        ),
                        None => previewed.pose,
                    };
                    self.human = Some(pose);
                }
            }
        }
        if self.playback.is_none() && !self.morphs.is_empty() {
            self.faces.write(&self.morphs, &mut self.instance);
        }
        if let (Some(body), Some(pose)) = (&self.body, &self.human) {
            gaze(&mut self.instance, body, pose);
        }
        true
    }

    fn dress(&mut self, time: f32) {
        match &self.playback {
            Some(playback) => self.wardrobe.hidden_at(
                &playback.take().outfit,
                time * FRAMES_PER_SECOND,
                &mut self.hidden,
            ),
            None => self.hidden.clear(),
        }
    }

    pub(super) fn absent(&self) -> Vec<MaterialId> {
        self.playback.as_ref().map_or_else(Vec::new, |playback| {
            self.wardrobe.absent(&playback.take().outfit)
        })
    }

    pub(super) fn hold(&mut self, pending: Option<&Pending>) -> bool {
        let pending = pending.filter(|pending| pending.figure == self.id);
        let holding = match pending.and_then(|pending| pending.pose.as_ref()) {
            Some(PendingPose::Bones(bones)) => Holding::Bones(
                bones
                    .iter()
                    .filter_map(|(index, local)| {
                        let bone = self.skeleton.bone(*index)?;
                        Some((
                            bone.node,
                            Transform {
                                translation: bone.rest + local.translation,
                                rotation: bone.rest_rotation * local.rotation,
                                scale: Vec3::ONE,
                            },
                        ))
                    })
                    .collect(),
            ),
            Some(PendingPose::Human(posture)) => match &self.body {
                Some(body) => Holding::Human(Box::new(Previewed {
                    pose: posture.shown,
                    locals: body.locals(&posture.shown),
                })),
                None => Holding::Nothing,
            },
            None => Holding::Nothing,
        };
        let morphs = pending.map_or_else(MorphWeights::default, |pending| pending.morphs.clone());
        if holding == self.holding && morphs == self.morphs {
            return false;
        }
        self.holding = holding;
        self.morphs = morphs;
        self.rested = false;
        true
    }

    pub(super) fn bone_world(&self, bone: &str) -> Option<Mat4> {
        self.skeleton.world_of(&self.instance, bone)
    }

    pub(super) fn bone_frame(&self, bone: &str) -> Option<Mat4> {
        self.skeleton.frame_of(&self.instance, bone)
    }

    fn above(&self, node: NodeId) -> Mat4 {
        self.instance.pose().parent_worlds().above(
            self.instance.model(),
            node,
            self.instance.worlds(),
        )
    }

    fn carry(&self) -> Mat4 {
        let Some(hips) = self
            .body
            .as_ref()
            .and_then(|body| body.mapping().node(HumanBone::Hips))
        else {
            return Mat4::IDENTITY;
        };
        let model = self.instance.model();
        let pose = self.instance.pose();
        let mut chain = Vec::new();
        let mut cursor = Some(hips);
        while let Some(node) = cursor {
            chain.push(node);
            cursor = model.node(node).parent;
        }
        if chain.iter().all(|node| pose.parent_world(*node).is_none()) {
            return Mat4::IDENTITY;
        }
        let unparented = chain.iter().rev().fold(Mat4::IDENTITY, |carried, node| {
            carried * self.above(*node).inverse() * self.instance.world(*node)
        });
        self.instance.world(hips) * unparented.inverse()
    }

    pub(super) fn poser(&mut self, moved: bool) -> Poser<'_> {
        Poser {
            name: &self.name,
            skeleton: &self.skeleton,
            take: self
                .playback
                .as_deref()
                .map(|playback| playback.take().as_ref()),
            instance: &mut self.instance,
            moved,
        }
    }

    pub(super) fn projection(&self, view_projection: Mat4) -> Projection {
        Projection {
            figure: self.id,
            view_projection,
            carry: self.carry(),
            worlds: self
                .skeleton
                .bones()
                .iter()
                .map(|bone| self.instance.world(bone.node))
                .collect(),
            above: self
                .skeleton
                .bones()
                .iter()
                .map(|bone| self.above(bone.node))
                .collect(),
            human: self
                .body
                .as_ref()
                .zip(self.human)
                .map(|(body, pose)| body.fk(&pose)),
            grips: Vec::new(),
        }
    }
}

pub(crate) struct Performance {
    pub motion: FigureMotion,
    visible: bool,
    human: Option<HumanPose>,
    estimated: bool,
}

pub(crate) fn perform(
    playback: Option<&TakePlayback>,
    body: Option<&Body>,
    morphs: &MorphWeights,
    instance: &mut Instance,
    time: f32,
) -> Performance {
    let Some(playback) = playback else {
        rest_pose(instance);
        if let Some(puppet) = instance.rig_as_mut::<Puppet>() {
            puppet.reach_everywhere();
        }
        return Performance {
            motion: FigureMotion::Resting,
            visible: true,
            human: body.map(|body| *body.rest_pose()),
            estimated: false,
        };
    };
    let posed = playback.perform(body, morphs, instance, time);
    Performance {
        motion: FigureMotion::Moving,
        visible: posed.visible,
        human: posed.human,
        estimated: posed.estimated,
    }
}

fn write(instance: &mut Instance, body: &Body, locals: &[Transform]) {
    let pose = instance.pose_mut();
    for (node, local) in body.driven_nodes().iter().zip(locals) {
        pose.set_local(*node, *local);
    }
    release(instance, body);
}
