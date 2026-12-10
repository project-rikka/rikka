use animator_inspector::CurveEditing;
use std::sync::Arc;

use animator_cast::{BoneTool, Figure, FigureId, MmdPlace, Shot, Skeleton, Subject};
use animator_edit::{Change, Key, KeyId, Keyed, mirrored_local, mirrored_name};
use animator_mmd_layout::{BoneWork, CurveWork};
use animator_motion::Take;
use animator_sheet::Lane;
use animator_stage::Local;
use rikka_model::glam::Vec3;
use rikka_model::mmd::{MMD_UNIT_SCALE, Pmx, PmxPhysics, VmdBoneFrame, VmdCurve};
use rustc_hash::FxHashSet;

use super::frames::lane_ids;
use super::{Correction, MmdDialog, Numeric, PoseClip, Reach, local_of, place_of};
use crate::animator::Animator;

const CENTER: [&str; 3] = ["センター", "center", "Center"];

fn physics_bones(figure: &Figure) -> Vec<String> {
    let Some(pmx) = figure.model.extensions.get::<Pmx>() else {
        return Vec::new();
    };
    pmx.rigid_bodies
        .iter()
        .filter(|body| body.physics != PmxPhysics::Static)
        .filter_map(|body| pmx.bones.get(body.bone?))
        .map(|bone| bone.name.clone())
        .collect()
}

impl Animator {
    fn posed_figure(&self) -> Option<(FigureId, Arc<Skeleton>, Arc<Take>)> {
        let Some(Subject::Figure(id)) = self.subject else {
            return None;
        };
        let figure = self.cast.figure(id)?;
        Some((id, Arc::clone(&figure.skeleton), Arc::clone(&figure.take)))
    }

    pub(super) fn local_now(&self, id: FigureId, take: &Take, index: usize, name: &str) -> Local {
        self.stage
            .lock()
            .local_at(id, self.transport.frame(), take, index, name)
    }

    pub(super) fn hold_bones(&mut self, id: FigureId, held: Vec<(usize, Local)>) {
        if self.transport.is_playing() {
            self.transport.pause();
        }
        let frame = self.transport.frame();
        let mut stage = self.stage.lock();
        for (index, local) in held {
            stage.hold(id, frame, index, local);
        }
    }

    pub(crate) fn choose_next_bone(&mut self, forward: bool) {
        let Some(subject) = self.subject else {
            return;
        };
        let lanes: Vec<Lane> = self
            .cast
            .sheet(subject)
            .lanes()
            .filter(|lane| matches!(lane, Lane::Bone(_) | Lane::Morph(_) | Lane::Part(_)))
            .cloned()
            .collect();
        if lanes.is_empty() {
            return;
        }
        let at = self
            .timeline
            .chosen_lane()
            .and_then(|lane| lanes.iter().position(|held| *held == lane));
        let next = match (at, forward) {
            (None, _) => 0,
            (Some(at), true) => (at + 1).min(lanes.len() - 1),
            (Some(at), false) => at.saturating_sub(1),
        };
        self.timeline.choose_lane(lanes[next].clone());
    }

    pub(crate) fn open_numeric(&mut self) {
        let numeric = match self.subject {
            Some(Subject::Camera) => {
                let shot = self.stage.lock().current_shot();
                let place = place_of(Local {
                    translation: shot.target(),
                    rotation: rikka_model::glam::Quat::IDENTITY,
                });
                let rotation = -shot.angles();
                Numeric {
                    reach: Reach::Camera,
                    position: place.position.to_array(),
                    angles: [
                        rotation.x.to_degrees(),
                        rotation.y.to_degrees(),
                        rotation.z.to_degrees(),
                    ],
                    distance: shot.distance() / MMD_UNIT_SCALE,
                }
            }
            Some(Subject::Figure(_)) => {
                let Some((id, skeleton, take)) = self.posed_figure() else {
                    return;
                };
                let Some(index) = self.chosen_bone() else {
                    return;
                };
                let Some(bone) = skeleton.bone(index) else {
                    return;
                };
                let place = place_of(self.local_now(id, &take, index, &bone.name));
                Numeric {
                    reach: Reach::Bones,
                    position: place.position.to_array(),
                    angles: place.angles.to_array(),
                    distance: 0.0,
                }
            }
            _ => return,
        };
        self.open_mmd_dialog(MmdDialog::Numeric(numeric));
    }

    pub(super) fn enter_numbers(&mut self, numeric: Numeric) {
        match numeric.reach {
            Reach::Camera => {
                let target = MmdPlace::point(Vec3::from_array(numeric.position));
                let angles = -Vec3::from_array(numeric.angles.map(f32::to_radians));
                let distance = numeric.distance * MMD_UNIT_SCALE;
                self.stage.lock().reframe(|shot, _| {
                    *shot = shot
                        .with_target(target)
                        .with_angles(angles)
                        .with_distance(distance);
                });
            }
            Reach::Bones => {
                let (Some((id, _, _)), Some(index)) = (self.posed_figure(), self.chosen_bone())
                else {
                    return;
                };
                let local = local_of(MmdPlace {
                    position: Vec3::from_array(numeric.position),
                    angles: Vec3::from_array(numeric.angles),
                });
                self.hold_bones(id, vec![(index, local)]);
            }
        }
    }

    pub(crate) fn zero_angles(&mut self) {
        match self.subject {
            Some(Subject::Camera) => {
                self.stage
                    .lock()
                    .reframe(|shot, _| *shot = shot.with_angles(Shot::default().angles()));
            }
            Some(Subject::Figure(_)) => {
                let Some((id, skeleton, take)) = self.posed_figure() else {
                    return;
                };
                let held = self
                    .timeline
                    .chosen_bones(&skeleton)
                    .into_iter()
                    .filter_map(|index| {
                        let bone = skeleton.bone(index)?;
                        let local = self.local_now(id, &take, index, &bone.name);
                        Some((
                            index,
                            Local {
                                rotation: rikka_model::glam::Quat::IDENTITY,
                                ..local
                            },
                        ))
                    })
                    .collect();
                self.hold_bones(id, held);
            }
            _ => {}
        }
    }

    pub(crate) fn open_correction(&mut self) {
        let reach = match self.subject {
            Some(Subject::Camera) => Reach::Camera,
            Some(Subject::Figure(_)) => Reach::Bones,
            _ => return,
        };
        self.open_mmd_dialog(MmdDialog::Correction(Correction::new(reach)));
    }

    pub(super) fn correct(&mut self, correction: Correction) {
        let Some(subject) = self.subject else {
            return;
        };
        let Some(motion) = self.motion_of(subject) else {
            return;
        };
        let picked = self.timeline.picked();
        let keys = motion.gather_keys(&picked);
        let corrected: Vec<Key> = keys
            .iter()
            .cloned()
            .map(|key| match key {
                Key::Bone(frame) if correction.reach == Reach::Bones => {
                    let place = place_of(Local {
                        translation: frame.translation,
                        rotation: frame.rotation,
                    });
                    let position = Vec3::from_array(
                        [0, 1, 2].map(|axis| correction.position[axis].apply(place.position[axis])),
                    );
                    let angles = Vec3::from_array(
                        [0, 1, 2].map(|axis| correction.angles[axis].apply(place.angles[axis])),
                    );
                    let local = local_of(MmdPlace { position, angles });
                    Key::Bone(VmdBoneFrame {
                        translation: local.translation,
                        rotation: local.rotation,
                        ..frame
                    })
                }
                Key::Camera(mut frame) if correction.reach == Reach::Camera => {
                    let place = place_of(Local {
                        translation: frame.target,
                        rotation: rikka_model::glam::Quat::IDENTITY,
                    });
                    let position = Vec3::from_array(
                        [0, 1, 2].map(|axis| correction.position[axis].apply(place.position[axis])),
                    );
                    frame.target = MmdPlace::point(position);
                    let degrees = frame.rotation.to_array().map(f32::to_degrees);
                    frame.rotation = Vec3::from_array(
                        [0, 1, 2]
                            .map(|axis| correction.angles[axis].apply(degrees[axis]).to_radians()),
                    );
                    let distance = correction.distance.apply(-frame.distance / MMD_UNIT_SCALE);
                    frame.distance = -distance * MMD_UNIT_SCALE;
                    frame.angle = correction
                        .fov
                        .apply(frame.angle as f32)
                        .round()
                        .clamp(1.0, 179.0) as u32;
                    Key::Camera(frame)
                }
                key => key,
            })
            .collect();
        self.commit(subject, Change::laying(&motion, corrected));
        self.timeline.pick(picked);
    }

    pub(crate) fn open_center_bias(&mut self) {
        self.open_mmd_dialog(MmdDialog::CenterBias([0.0; 3]));
    }

    pub(super) fn bias_center(&mut self, bias: [f32; 3]) {
        let Some((_, skeleton, _)) = self.posed_figure() else {
            return;
        };
        let Some(subject) = self.subject else {
            return;
        };
        let Some(center) = CENTER
            .iter()
            .find(|name| skeleton.find(name).is_some())
            .map(|name| (*name).to_owned())
        else {
            return;
        };
        let shift = MmdPlace::point(Vec3::from_array(bias));
        let lane = Lane::Bone(center);
        let picked = self.timeline.picked();
        let frames: FxHashSet<u32> = picked
            .iter()
            .filter(|id| id.lane == lane)
            .map(|id| id.frame)
            .collect();
        let every = frames.is_empty();
        self.rework(
            subject,
            |held| *held == lane,
            |keys| {
                keys.into_iter()
                    .map(|key| match key {
                        Key::Bone(mut frame) if every || frames.contains(&frame.frame) => {
                            frame.translation += shift;
                            Key::Bone(frame)
                        }
                        key => key,
                    })
                    .collect()
            },
        );
        self.timeline.pick(picked);
    }

    pub(crate) fn pick_physics_bones(&mut self) {
        let Some((id, skeleton, _)) = self.posed_figure() else {
            return;
        };
        let lanes: Vec<Lane> = self
            .cast
            .figure(id)
            .map(physics_bones)
            .unwrap_or_default()
            .into_iter()
            .filter(|name| skeleton.find(name).is_some())
            .map(Lane::Bone)
            .collect();
        self.timeline.mark_lanes(lanes);
    }

    pub(crate) fn pick_physics_keys(&mut self, physics_on: bool) {
        let Some(subject @ Subject::Figure(_)) = self.subject else {
            return;
        };
        let Some(motion) = self.motion_of(subject) else {
            return;
        };
        let ids = lane_ids(
            &self.cast.sheet(subject),
            |lane| matches!(lane, Lane::Bone(_)),
            |_| true,
        );
        let picked: FxHashSet<KeyId> = motion
            .gather_keys(&ids)
            .into_iter()
            .filter(|key| matches!(key, Key::Bone(frame) if frame.physics_off != physics_on))
            .map(|key| key.id())
            .collect();
        self.timeline.pick(picked);
    }

    pub(crate) fn set_physics_keys(&mut self, physics_on: bool) {
        let Some(subject @ Subject::Figure(_)) = self.subject else {
            return;
        };
        let Some(motion) = self.motion_of(subject) else {
            return;
        };
        let picked = self.timeline.picked();
        let keys: Vec<Key> = motion
            .gather_keys(&picked)
            .into_iter()
            .map(|key| match key {
                Key::Bone(frame) => Key::Bone(VmdBoneFrame {
                    physics_off: !physics_on,
                    ..frame
                }),
                key => key,
            })
            .collect();
        self.commit(subject, Change::laying(&motion, keys));
        self.timeline.pick(picked);
    }
}

impl BoneWork for Animator {
    fn set_tool(&mut self, tool: BoneTool) {
        self.set_bone_tool(tool);
    }

    fn pick_all_bones(&mut self) {
        let Some(subject @ Subject::Figure(_)) = self.subject else {
            return;
        };
        let lanes: Vec<Lane> = self
            .cast
            .sheet(subject)
            .lanes()
            .filter(|lane| matches!(lane, Lane::Bone(_)))
            .cloned()
            .collect();
        self.timeline.mark_lanes(lanes);
    }

    fn pick_unregistered_bones(&mut self) {
        let Some((id, skeleton, _)) = self.posed_figure() else {
            return;
        };
        let frame = self.transport.frame();
        let mut bones: Vec<usize> = self
            .stage
            .lock()
            .pending_at(id, frame)
            .and_then(|pending| pending.bones().map(|bones| bones.keys().copied().collect()))
            .unwrap_or_default();
        bones.sort_unstable();
        let lanes = bones
            .into_iter()
            .filter_map(|index| skeleton.bone(index))
            .map(|bone| Lane::Bone(bone.name.clone()))
            .collect();
        self.timeline.mark_lanes(lanes);
    }

    fn copy_pose(&mut self) {
        let Some((id, skeleton, take)) = self.posed_figure() else {
            return;
        };
        let bones = self
            .timeline
            .chosen_bones(&skeleton)
            .into_iter()
            .filter_map(|index| {
                let bone = skeleton.bone(index)?;
                Some((
                    bone.name.clone(),
                    self.local_now(id, &take, index, &bone.name),
                ))
            })
            .collect::<Vec<_>>();
        if !bones.is_empty() {
            self.mmd.pose = Some(PoseClip { bones });
        }
    }

    fn can_paste_pose(&self) -> bool {
        self.mmd.pose.is_some()
            && matches!(self.subject, Some(Subject::Figure(_)))
            && !self.transport.is_playing()
    }

    fn paste_pose(&mut self, mirrored: bool) {
        let (Some((id, skeleton, _)), Some(pose)) = (self.posed_figure(), self.mmd.pose.clone())
        else {
            return;
        };
        let held = pose
            .bones
            .into_iter()
            .filter_map(|(name, local)| {
                let (name, local) = match mirrored {
                    false => (name, local),
                    true => {
                        let name = mirrored_name(&name)
                            .filter(|name| skeleton.find(name).is_some())
                            .unwrap_or(name);
                        let (translation, rotation) =
                            mirrored_local(local.translation, local.rotation);
                        (
                            name,
                            Local {
                                translation,
                                rotation,
                            },
                        )
                    }
                };
                Some((skeleton.find(&name)?, local))
            })
            .collect();
        self.hold_bones(id, held);
    }

    fn can_register(&self) -> bool {
        Animator::can_register(self)
    }

    fn has_unregistered(&self) -> bool {
        Animator::has_unregistered(self)
    }

    fn register(&mut self) {
        Animator::register(self);
    }

    fn reset_bones(&mut self) {
        let Some((id, skeleton, _)) = self.posed_figure() else {
            return;
        };
        let held = self
            .timeline
            .chosen_bones(&skeleton)
            .into_iter()
            .map(|index| (index, Local::default()))
            .collect();
        self.hold_bones(id, held);
    }
}

impl CurveWork for Animator {
    fn copy_curve(&mut self) {
        self.mmd.curve = Some(self.shown_curve());
    }

    fn has_copied_curve(&self) -> bool {
        self.mmd.curve.is_some()
    }

    fn paste_curve(&mut self) {
        if let Some(curve) = self.mmd.curve {
            self.bend(curve);
        }
    }

    fn flatten_curve(&mut self) {
        self.bend(VmdCurve::default());
    }
}
