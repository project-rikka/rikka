use std::f32::consts::{FRAC_PI_2, PI};

use animator_body::{Body, Dof, HumanBone, HumanPose, Worlds, muscle_of, muscles};
use rikka_model_core::glam::{EulerRot, Quat, Vec3};

use crate::effector::Pin;
use crate::handle::Handle;
use crate::rotate::{CarrierRoll, Spin, finish};
use crate::turns::parent_turn;

const DOFS: [Dof; 3] = [Dof::Bend, Dof::Side, Dof::Twist];
const ROOT_ORDER: EulerRot = EulerRot::YXZ;
const SHARED: f32 = 1e-6;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct JointAxis {
    handle: Handle,
    dof: Dof,
}

impl Handle {
    #[must_use]
    pub fn axes(&self, body: &Body) -> Vec<JointAxis> {
        DOFS.into_iter()
            .filter_map(|dof| self.axis(body, dof))
            .collect()
    }

    #[must_use]
    pub fn axis(&self, body: &Body, dof: Dof) -> Option<JointAxis> {
        let axis = JointAxis { handle: *self, dof };
        (self.turns_root() || !axis.bones(body).is_empty()).then_some(axis)
    }
}

struct RootAngles {
    yaw: f32,
    pitch: f32,
    roll: f32,
}

impl RootAngles {
    fn of(rotation: Quat) -> Self {
        let (yaw, pitch, roll) = rotation.to_euler(ROOT_ORDER);
        Self { yaw, pitch, roll }
    }

    fn get(&self, dof: Dof) -> f32 {
        match dof {
            Dof::Twist => self.yaw,
            Dof::Bend => self.pitch,
            Dof::Side => self.roll,
        }
    }

    fn with(mut self, dof: Dof, angle: f32) -> Quat {
        match dof {
            Dof::Twist => self.yaw = angle,
            Dof::Bend => self.pitch = angle,
            Dof::Side => self.roll = angle,
        }
        Quat::from_euler(ROOT_ORDER, self.yaw, self.pitch, self.roll)
    }

    fn axis(&self, dof: Dof) -> Vec3 {
        let yawed = Quat::from_rotation_y(self.yaw);
        match dof {
            Dof::Twist => Vec3::Y,
            Dof::Bend => yawed * Vec3::X,
            Dof::Side => yawed * Quat::from_rotation_x(self.pitch) * Vec3::Z,
        }
    }
}

impl JointAxis {
    #[must_use]
    pub fn handle(&self) -> Handle {
        self.handle
    }

    #[must_use]
    pub fn dof(&self) -> Dof {
        self.dof
    }

    fn bones(&self, body: &Body) -> Vec<HumanBone> {
        let candidates = match (self.handle, self.dof) {
            (Handle::Toes(side), _) if !body.has(side.toes()) => Vec::new(),
            (Handle::Hand(side), Dof::Twist) => vec![side.arm().chain()[1]],
            (handle, _) => handle.turned(body),
        };
        candidates
            .into_iter()
            .filter(|bone| body.axis(*bone, self.dof).is_some())
            .collect()
    }

    fn muscles(&self, body: &Body) -> Vec<usize> {
        self.bones(body)
            .into_iter()
            .filter_map(|bone| muscle_of(bone, self.dof))
            .collect()
    }

    #[must_use]
    pub fn direction(&self, body: &Body, worlds: &Worlds) -> Option<Vec3> {
        if self.handle.turns_root() {
            return Some(RootAngles::of(worlds.rotation(HumanBone::Hips)).axis(self.dof));
        }
        let bone = *self.bones(body).first()?;
        let frame = match self.dof {
            Dof::Twist => worlds.rotation(bone),
            Dof::Bend | Dof::Side => parent_turn(body, worlds, bone),
        };
        Some(frame * body.axis(bone, self.dof)?)
    }

    #[must_use]
    pub fn angle(&self, body: &Body, pose: &HumanPose) -> f32 {
        if self.handle.turns_root() {
            return RootAngles::of(pose.root_rot).get(self.dof);
        }
        self.muscles(body)
            .into_iter()
            .map(|index| muscles()[index].angle(pose.muscles[index]))
            .sum()
    }

    #[must_use]
    pub fn range(&self, body: &Body, pose: &HumanPose, limits: bool) -> Option<(f32, f32)> {
        if self.handle.turns_root() {
            return None;
        }
        Some(
            self.muscles(body)
                .into_iter()
                .map(|index| {
                    let muscle = muscles()[index];
                    let (low, high) = muscle.bounds_around(limits, pose.muscles[index]);
                    (muscle.angle(low), muscle.angle(high))
                })
                .fold((0.0, 0.0), |(low, high), (one, two)| {
                    (low + one, high + two)
                }),
        )
    }

    #[must_use]
    pub fn extent(&self, body: &Body, pose: &HumanPose, limits: bool) -> (f32, f32) {
        self.range(body, pose, limits).unwrap_or(match self.dof {
            Dof::Bend => (-FRAC_PI_2, FRAC_PI_2),
            Dof::Side | Dof::Twist => (-PI, PI),
        })
    }

    #[must_use]
    pub fn turn(
        &self,
        body: &Body,
        pose: &HumanPose,
        by: f32,
        pins: &[Pin],
        limits: bool,
    ) -> HumanPose {
        if self.dof == Dof::Twist && !self.handle.turns_root() {
            return self.set(body, pose, self.angle(body, pose) + by, pins, limits);
        }
        match self.direction(body, &body.fk(pose)) {
            Some(axis) => self.spin(body, pose, Quat::from_axis_angle(axis, by), pins, limits),
            None => *pose,
        }
    }

    #[must_use]
    pub fn set(
        &self,
        body: &Body,
        pose: &HumanPose,
        angle: f32,
        pins: &[Pin],
        limits: bool,
    ) -> HumanPose {
        if self.handle.turns_root() {
            let desired = RootAngles::of(pose.root_rot).with(self.dof, angle);
            return self.spin(body, pose, desired * pose.root_rot.inverse(), pins, limits);
        }
        let by = angle - self.angle(body, pose);
        let rooms: Vec<(usize, f32)> = self
            .muscles(body)
            .into_iter()
            .map(|index| {
                let muscle = muscles()[index];
                let (low, high) = muscle.bounds_around(limits, pose.muscles[index]);
                let now = muscle.angle(pose.muscles[index]);
                let room = match by >= 0.0 {
                    true => muscle.angle(high) - now,
                    false => now - muscle.angle(low),
                };
                (index, room.max(0.0))
            })
            .collect();
        let total: f32 = rooms.iter().map(|(_, room)| room).sum();
        let mut moved = *pose;
        for &(index, room) in &rooms {
            let share = match total > SHARED {
                true => by * room / total,
                false => by / rooms.len() as f32,
            };
            let muscle = muscles()[index];
            moved.muscles[index] = muscle.value(muscle.angle(moved.muscles[index]) + share);
        }
        body.clamp_around(&mut moved, pose, limits);
        finish(body, pose, moved, &body.fk(pose), self.handle, pins, limits)
    }

    fn spin(
        &self,
        body: &Body,
        pose: &HumanPose,
        turn: Quat,
        pins: &[Pin],
        limits: bool,
    ) -> HumanPose {
        let bones = match self.handle.turns_root() {
            true => vec![HumanBone::Hips],
            false => self.bones(body),
        };
        Spin {
            handle: self.handle,
            bones: &bones,
            turn,
            roll: CarrierRoll::Kept,
        }
        .apply(body, pose, pins, limits)
    }
}

#[must_use]
pub fn reset_joint(
    body: &Body,
    pose: &HumanPose,
    handle: Handle,
    pins: &[Pin],
    limits: bool,
) -> HumanPose {
    let rest = body.rest_pose();
    if handle.turns_root() {
        return Spin {
            handle,
            bones: &[HumanBone::Hips],
            turn: rest.root_rot * pose.root_rot.inverse(),
            roll: CarrierRoll::Kept,
        }
        .apply(body, pose, pins, limits);
    }
    let mut moved = *pose;
    for index in handle
        .axes(body)
        .into_iter()
        .flat_map(|axis| axis.muscles(body))
    {
        moved.muscles[index] = rest.muscles[index];
    }
    body.clamp_around(&mut moved, pose, limits);
    finish(body, pose, moved, &body.fk(pose), handle, pins, limits)
}

#[must_use]
pub fn mirror_joint(
    body: &Body,
    pose: &HumanPose,
    handle: Handle,
    pins: &[Pin],
    limits: bool,
) -> HumanPose {
    let mirrored = handle.mirrored();
    let mut moved = *pose;
    for axis in handle.axes(body) {
        let Some(opposite) = mirrored.axis(body, axis.dof) else {
            continue;
        };
        for (from, to) in axis.muscles(body).into_iter().zip(opposite.muscles(body)) {
            moved.muscles[to] = pose.muscles[from];
        }
    }
    body.clamp_around(&mut moved, pose, limits);
    finish(body, pose, moved, &body.fk(pose), mirrored, pins, limits)
}
