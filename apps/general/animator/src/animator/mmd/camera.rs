use std::f32::consts::FRAC_PI_2;

use animator_cast::{Shot, Subject};
use animator_mmd_layout::{CameraWork, FOV_DEGREES, Tracking, ViewWork, Viewpoint};
use rikka_model::glam::Vec3;

use crate::animator::Animator;

impl Animator {
    pub(crate) fn track_view(&mut self) {
        let Some(tracking) = self.mmd.controls.tracking.filter(|_| self.is_mmd()) else {
            return;
        };
        let Some(Subject::Figure(id)) = self.subject else {
            return;
        };
        let Some(figure) = self.cast.figure(id) else {
            return;
        };
        let bone = match tracking {
            Tracking::Bone => self.timeline.chosen_bone(&figure.skeleton),
            Tracking::Model => None,
        };
        let mut stage = self.stage.lock();
        let Some(spot) = stage
            .projection()
            .filter(|projection| projection.figure == id)
            .and_then(|projection| match bone {
                Some(index) => projection.worlds.get(index),
                None => projection.worlds.first(),
            })
            .map(|world| world.w_axis.truncate())
        else {
            return;
        };
        stage.reframe(|shot, mounted| {
            if !mounted {
                *shot = shot.with_target(spot);
            }
        });
    }
}

impl CameraWork for Animator {
    fn fov(&self) -> f32 {
        self.stage.lock().current_shot().fov().to_degrees().round()
    }

    fn set_fov(&mut self, degrees: f32) {
        let radians = degrees
            .clamp(*FOV_DEGREES.start(), *FOV_DEGREES.end())
            .to_radians();
        self.stage
            .lock()
            .reframe(|shot, _| *shot = shot.with_fov(radians));
    }

    fn perspective(&self) -> bool {
        self.stage.lock().current_shot().is_perspective()
    }

    fn set_perspective(&mut self, on: bool) {
        self.stage
            .lock()
            .reframe(|shot, _| *shot = shot.with_perspective(on));
    }

    fn register_camera(&mut self) {
        if self.transport.is_playing() {
            self.transport.pause();
        }
        let frame = self.transport.frame();
        self.in_undo_group(|animator| Animator::register_camera(animator, frame));
    }

    fn reset_camera(&mut self) {
        self.stage.lock().reframe(|shot, _| *shot = Shot::default());
    }
}

impl ViewWork for Animator {
    fn view_from(&mut self, viewpoint: Viewpoint) {
        let (pitch, yaw) = match viewpoint {
            Viewpoint::Front => (0.0, 0.0),
            Viewpoint::Back => (0.0, std::f32::consts::PI),
            Viewpoint::Left => (0.0, FRAC_PI_2),
            Viewpoint::Right => (0.0, -FRAC_PI_2),
            Viewpoint::Top => (-FRAC_PI_2 + f32::EPSILON.sqrt(), 0.0),
            Viewpoint::Bottom => (FRAC_PI_2 - f32::EPSILON.sqrt(), 0.0),
        };
        self.stage
            .lock()
            .reframe(|shot, _| *shot = shot.with_angles(Vec3::new(pitch, yaw, 0.0)));
    }

    fn track(&mut self, tracking: Option<Tracking>) {
        self.mmd.controls.tracking = tracking;
        self.track_view();
    }
}
