use std::sync::Arc;

use animator_assistant::{BoneRef, CameraKey, Placement};
use animator_cast::{Orbit, Shot, Subject};
use animator_edit::{Change, Key};
use animator_motion::{Cut, CutKey, FollowKey};
use rikka_model::mmd::{VmdCameraInterpolation, VmdCurve};
use serde_json::{Value as Json, json};

use super::{Outcome, round, rounded};

use crate::animator::Animator;
use crate::animator::subject_motion::SubjectMotion;

pub(crate) fn shot_of(placement: &Placement) -> Shot {
    let (yaw, elevation, distance) = placement.orbit();
    Shot::placed(
        placement.target,
        Orbit {
            yaw,
            elevation,
            roll: placement.roll,
            distance,
            fov: placement.fov,
        },
    )
}

pub(super) fn shot_json(shot: &Shot) -> Json {
    let orbit = shot.orbit();
    json!({
        "target": rounded(shot.target()),
        "yaw": round(orbit.yaw),
        "elevation": round(orbit.elevation),
        "distance": round(orbit.distance),
        "roll": round(orbit.roll),
        "fov": round(orbit.fov),
    })
}

fn camera_interpolation(curve: VmdCurve) -> VmdCameraInterpolation {
    VmdCameraInterpolation {
        x: curve,
        y: curve,
        z: curve,
        rotation: curve,
        distance: curve,
        angle: curve,
    }
}

impl Animator {
    pub(super) fn key_camera(&mut self, keys: &[CameraKey]) -> Outcome {
        let subject_motion = self.camera_motion().map_or_else(
            || SubjectMotion::Camera(Arc::default()),
            SubjectMotion::Camera,
        );
        let standing = self.camera_motion().unwrap_or_default();
        let new_keys: Vec<Key> = keys
            .iter()
            .map(|key| {
                let interpolation = match key.curve {
                    Some(curve) => camera_interpolation(curve),
                    None => standing.tracks().key(&(), key.frame).map_or_else(
                        || camera_interpolation(VmdCurve::LINEAR),
                        |frame| frame.interpolation,
                    ),
                };
                Key::Camera(shot_of(&key.placement).keyed(key.frame, interpolation))
            })
            .collect();
        self.commit(Subject::Camera, Change::laying(&subject_motion, new_keys));
        Ok(Json::Null)
    }

    pub(super) fn key_follow(&mut self, bone: Option<&BoneRef>, frame: Option<u32>) -> Outcome {
        let anchor = bone
            .map(|bone| self.bone_called(bone).map(|(_, anchor)| anchor))
            .transpose()?;
        let frame = self.frame_or_now(frame);
        self.lay(
            Subject::Camera,
            vec![Key::Follow(FollowKey { frame, anchor })],
        );
        Ok(Json::Null)
    }

    pub(super) fn key_cut_to(&mut self, camera: Option<String>, frame: Option<u32>) -> Outcome {
        let cut = match camera {
            Some(camera) => {
                self.camera_item(&camera)?;
                Cut::Item(camera)
            }
            None => Cut::Scene,
        };
        let frame = self.frame_or_now(frame);
        self.lay(Subject::Camera, vec![Key::Cut(CutKey { frame, cut })]);
        Ok(Json::Null)
    }

    pub(super) fn read_camera(&self, frame: u32) -> Json {
        let film = self.camera_motion().unwrap_or_default();
        let shot = film
            .pose_at(animator_cast::time_of(frame))
            .map_or(Json::Null, |pose| shot_json(&Shot::from(pose)));
        json!({
            "shot": shot,
            "view": shot_json(&self.stage.lock().current_shot()),
        })
    }
}
