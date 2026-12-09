use std::sync::Arc;

use animator_body::{Body, Faces, HandPreset, HumanBone, HumanPose, MorphWeights, Side};
use animator_fit::Physique;
use animator_hold::Holds;
use animator_motion::{CameraMotion, DetailPlayback, MorphPlayback, MotionBake, Take, Written};
use rikka_model::glam::{EulerRot, Vec3};
use rikka_model::mmd::{FRAMES_PER_SECOND, Puppet};
use rikka_model::vrm::{Avatar, Expressive, Gaze, LookAtKind, Vrm};
use rikka_model::{Instance, Model};

use crate::shot::Shot;
use crate::skeleton::Skeleton;

#[derive(Clone, Debug, Default)]
pub struct Eye {
    camera: Option<Arc<CameraMotion>>,
    skeletons: Arc<[(String, Arc<Skeleton>)]>,
}

impl Eye {
    pub fn new(
        camera: Option<Arc<CameraMotion>>,
        skeletons: impl IntoIterator<Item = (String, Arc<Skeleton>)>,
    ) -> Self {
        Self {
            camera,
            skeletons: skeletons.into_iter().collect(),
        }
    }

    pub fn at(&self, frame: u32) -> Vec3 {
        let time = frame as f32 / FRAMES_PER_SECOND;
        let Some(camera) = &self.camera else {
            return Shot::default().eye(None);
        };
        let mount = camera.follow_at(time).and_then(|anchor| {
            self.skeletons
                .iter()
                .find(|(figure, _)| *figure == anchor.figure)?
                .1
                .rest_frame_of(&anchor.bone)
        });
        camera
            .pose_at(time)
            .map_or_else(Shot::default, Shot::from)
            .eye(mount)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Performer<'a> {
    pub body: Option<&'a Arc<Body>>,
    pub physique: Option<&'a Arc<Physique>>,
    pub faces: &'a Arc<Faces>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Posed {
    pub visible: bool,
    pub human: Option<HumanPose>,
    pub estimated: bool,
}

#[derive(Debug)]
pub struct TakePlayback {
    detail: DetailPlayback,
    motion_bake: Option<Arc<MotionBake>>,
    morph_playback: MorphPlayback,
    holds: Arc<Holds>,
}

impl TakePlayback {
    pub fn bind(model: &Model, take: &Arc<Take>, performer: Performer<'_>, eye: &Eye) -> Self {
        Self {
            detail: DetailPlayback::new(model, Arc::clone(take)),
            motion_bake: bake(take, performer, eye),
            morph_playback: morph_playback(take, performer),
            holds: Arc::new(take.holds.clone()),
        }
    }

    pub fn rebind(
        &self,
        model: &Model,
        before: &Take,
        take: &Arc<Take>,
        performer: Performer<'_>,
        eye: &Eye,
    ) -> Self {
        let detail = self.detail.rebound(model, Arc::clone(take));
        let motion_bake = match (&self.motion_bake, &before.human, &take.human) {
            (Some(motion_bake), Some(was), Some(human)) => match human.dirty_since(was) {
                Some(dirty) => Some(Arc::new(
                    motion_bake.rebaked(human, dirty, |frame| eye.at(frame)),
                )),
                None => Some(Arc::clone(motion_bake)),
            },
            _ => bake(take, performer, eye),
        };
        let holds = match before.holds == take.holds {
            true => Arc::clone(&self.holds),
            false => Arc::new(take.holds.clone()),
        };
        Self {
            detail,
            motion_bake,
            morph_playback: morph_playback(take, performer),
            holds,
        }
    }

    pub fn rebaked(&self, take: &Arc<Take>, performer: Performer<'_>, eye: &Eye) -> Self {
        Self {
            detail: self.detail.clone(),
            motion_bake: bake(take, performer, eye),
            morph_playback: morph_playback(take, performer),
            holds: Arc::clone(&self.holds),
        }
    }

    pub fn detail(&self) -> &DetailPlayback {
        &self.detail
    }

    pub fn take(&self) -> &Arc<Take> {
        self.detail.take()
    }

    pub fn motion_bake(&self) -> Option<&Arc<MotionBake>> {
        self.motion_bake.as_ref()
    }

    pub fn morph_playback(&self) -> &MorphPlayback {
        &self.morph_playback
    }

    pub fn holds(&self) -> &Arc<Holds> {
        &self.holds
    }

    pub fn perform(
        &self,
        body: Option<&Body>,
        morphs: &MorphWeights,
        instance: &mut Instance,
        time: f32,
    ) -> Posed {
        rest(instance);
        let mut human = body.map(|body| *body.rest_pose());
        self.detail.write(time, instance.pose_mut());
        if let Some(puppet) = instance.rig_as_mut::<Puppet>() {
            self.detail.switch(time, puppet);
        }
        let mut estimated = false;
        if let (Some(motion_bake), Some(body)) = (&self.motion_bake, body) {
            let written = motion_bake.write(time, instance.pose_mut());
            release(instance, body);
            estimated = written == Written::Estimated;
            human = Some(match written {
                Written::Baked => fingers_between(motion_bake, time),
                Written::Estimated => motion_bake.pose_at(frame_at(time).round() as u32),
            });
        }
        self.morph_playback.write(time, morphs, instance);
        if let (Some(body), Some(pose)) = (body, human) {
            human = Some(close_hands(&self.holds, body, instance, time, pose));
        }
        Posed {
            visible: self.detail.visible(time),
            human,
            estimated,
        }
    }
}

pub fn rest(instance: &mut Instance) {
    let model = Arc::clone(instance.model());
    instance.pose_mut().reset(&model);
    instance.clear_expressions();
}

pub fn release(instance: &mut Instance, body: &Body) {
    if let Some(puppet) = instance.rig_as_mut::<Puppet>() {
        body.release(puppet);
    }
}

pub fn close_hands(
    holds: &Holds,
    body: &Body,
    instance: &mut Instance,
    time: f32,
    mut pose: HumanPose,
) -> HumanPose {
    let frame = time * FRAMES_PER_SECOND;
    let closing: Vec<Side> = Side::BOTH
        .into_iter()
        .filter(|side| {
            let closing = holds.closing(*side, frame);
            if closing > 0.0 {
                HandPreset::Pinch.blend(*side, &mut pose, closing);
            }
            closing > 0.0
        })
        .collect();
    body.write_fingers(&pose, &closing, instance.pose_mut());
    pose
}

pub fn gaze(instance: &mut Instance, body: &Body, pose: &HumanPose) {
    let expressed = instance
        .model()
        .extensions
        .get::<Vrm>()
        .is_some_and(|vrm| vrm.look_at.kind == LookAtKind::Expression);
    let Some(avatar) = instance.rig_as_mut::<Avatar>() else {
        return;
    };
    let gaze = expressed.then(|| {
        let left = body.local_rotation(HumanBone::LeftEye, pose);
        let right = body.local_rotation(HumanBone::RightEye, pose);
        let (yaw, pitch, _) = left.slerp(right, 0.5).to_euler(EulerRot::YXZ);
        Gaze { yaw, pitch }
    });
    avatar.set_gaze(gaze);
}

fn fingers_between(motion_bake: &MotionBake, time: f32) -> HumanPose {
    let frame = frame_at(time);
    let mut pose = motion_bake.pose_at(frame.round() as u32);
    let before = motion_bake.pose_at(frame.floor() as u32);
    let after = motion_bake.pose_at(frame.floor() as u32 + 1);
    let share = frame.fract();
    for side in Side::BOTH {
        for muscle in side.fingers() {
            pose.muscles[muscle] =
                before.muscles[muscle] + (after.muscles[muscle] - before.muscles[muscle]) * share;
        }
    }
    pose
}

fn frame_at(time: f32) -> f32 {
    (time * FRAMES_PER_SECOND).max(0.0)
}

fn morph_playback(take: &Arc<Take>, performer: Performer<'_>) -> MorphPlayback {
    MorphPlayback::new(Arc::clone(performer.faces), Arc::clone(take))
}

fn bake(take: &Take, performer: Performer<'_>, eye: &Eye) -> Option<Arc<MotionBake>> {
    let (body, human) = performer.body.zip(take.human.as_ref())?;
    Some(Arc::new(MotionBake::new(
        Arc::clone(body),
        performer.physique.cloned(),
        human,
        |frame| eye.at(frame),
    )))
}
