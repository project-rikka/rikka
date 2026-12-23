use animator_body::{Body, HumanPose, Limb};
use animator_solve::{look, reach};
use rikka_model_core::glam::Vec3;

use crate::part::GazeMode;
use crate::sample::PoseSample;

impl PoseSample {
    #[must_use]
    pub fn still(&self, body: &Body, eye: impl FnOnce() -> Vec3) -> HumanPose {
        self.gazing(body, self.pose, eye)
    }

    #[must_use]
    pub fn reached(&self, body: &Body, eye: impl FnOnce() -> Vec3) -> HumanPose {
        self.gazing(body, self.held(body), eye)
    }

    pub(crate) fn held(&self, body: &Body) -> HumanPose {
        let mut pose = self.pose;
        for limb in Limb::ALL {
            let pinned = self.pins[limb.index()];
            if pinned.weight > 0.0 {
                reach(
                    body,
                    &mut pose,
                    limb,
                    pinned.goal.position * body.scale(),
                    Some(pinned.goal.rotation),
                    pinned.weight,
                );
            }
        }
        pose
    }

    fn gazing(&self, body: &Body, mut pose: HumanPose, eye: impl FnOnce() -> Vec3) -> HumanPose {
        let gaze = self.gaze;
        let target = match gaze.mode {
            GazeMode::Off => None,
            GazeMode::Point => Some(gaze.target * body.scale()),
            GazeMode::Camera => Some(eye()),
        };
        if let Some(target) = target {
            look(body, &mut pose, target, gaze.weight, gaze.head_follow);
        }
        pose
    }
}
