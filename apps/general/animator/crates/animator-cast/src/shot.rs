use rikka_model::Bounds;
use rikka_model::glam::{EulerRot, Mat4, Quat, Vec3};
use rikka_model::mmd::{MMD_UNIT_SCALE, VmdCameraFrame, VmdCameraInterpolation, VmdCameraPose};
use rikka_renderer_3d::{Camera, orthographic_reversed, perspective_reversed_infinite};

use crate::camera_view::CameraView;
use crate::mmd_axis::MmdAxis;

const RESTING_HEIGHT: f32 = 10.0 * MMD_UNIT_SCALE;
const RESTING_DISTANCE: f32 = 45.0 * MMD_UNIT_SCALE;
const DISMOUNTED_DISTANCE: f32 = 20.0 * MMD_UNIT_SCALE;
const RESTING_FOV_DEGREES: f32 = 30.0;
pub(crate) const NEAREST: f32 = 0.02;
const FARTHEST: f32 = 500.0;
const CLOSEST: f32 = 0.05;
const TURN_PER_PIXEL: f32 = 0.006;
const DOLLY_PER_NOTCH: f32 = 1.12;
const MARGIN: f32 = 1.15;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    target: Vec3,
    yaw: f32,
    pitch: f32,
    roll: f32,
    distance: f32,
    fov: f32,
    perspective: bool,
}

impl Default for Shot {
    fn default() -> Self {
        Self {
            target: Vec3::new(0.0, RESTING_HEIGHT, 0.0),
            yaw: 0.0,
            pitch: 0.0,
            roll: 0.0,
            distance: RESTING_DISTANCE,
            fov: RESTING_FOV_DEGREES.to_radians(),
            perspective: true,
        }
    }
}

impl From<VmdCameraPose> for Shot {
    fn from(pose: VmdCameraPose) -> Self {
        Self {
            target: pose.target,
            yaw: -pose.angles.y,
            pitch: -pose.angles.x,
            roll: -pose.angles.z,
            distance: -pose.distance,
            fov: pose.fov,
            perspective: pose.perspective,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Orbit {
    pub yaw: f32,
    pub elevation: f32,
    pub roll: f32,
    pub distance: f32,
    pub fov: f32,
}

impl Shot {
    pub fn placed(target: Vec3, orbit: Orbit) -> Self {
        Self {
            target,
            yaw: orbit.yaw.to_radians(),
            pitch: -orbit.elevation.to_radians(),
            roll: -orbit.roll.to_radians(),
            distance: orbit.distance,
            fov: orbit.fov.to_radians(),
            perspective: true,
        }
    }

    pub fn target(&self) -> Vec3 {
        self.target
    }

    pub fn orbit(&self) -> Orbit {
        Orbit {
            yaw: self.yaw.to_degrees(),
            elevation: -self.pitch.to_degrees(),
            roll: -self.roll.to_degrees(),
            distance: self.distance,
            fov: self.fov.to_degrees(),
        }
    }

    pub fn framing(bounds: Bounds) -> Self {
        let resting = Self::default();
        let radius = bounds.radius().max(CLOSEST);
        Self {
            target: bounds.center(),
            distance: radius / (resting.fov * 0.5).sin() * MARGIN,
            ..resting
        }
    }

    pub fn mounted(&self) -> Self {
        Self {
            target: Vec3::ZERO,
            yaw: 0.0,
            pitch: 0.0,
            roll: 0.0,
            ..*self
        }
    }

    pub fn dismounted(&self, at: Vec3) -> Self {
        Self {
            target: at,
            yaw: 0.0,
            pitch: 0.0,
            roll: 0.0,
            distance: DISMOUNTED_DISTANCE,
            ..*self
        }
    }

    pub fn seen_through(view: &CameraView) -> Self {
        let (_, rotation, eye) = view.placement().to_scale_rotation_translation();
        let (yaw, pitch, roll) = rotation.to_euler(EulerRot::YXZ);
        Self {
            target: eye - rotation * Vec3::new(0.0, 0.0, DISMOUNTED_DISTANCE),
            yaw,
            pitch,
            roll,
            distance: DISMOUNTED_DISTANCE,
            fov: view.fov(),
            perspective: true,
        }
    }

    pub fn unmounted(&self, mount: Mat4) -> Self {
        let (_, rotation, eye) = self.placement(Some(mount)).to_scale_rotation_translation();
        let (yaw, pitch, roll) = rotation.to_euler(EulerRot::YXZ);
        let distance = self.target.z;
        Self {
            target: eye - rotation * Vec3::new(0.0, 0.0, distance),
            yaw,
            pitch,
            roll,
            distance,
            ..*self
        }
    }

    pub fn angles(&self) -> Vec3 {
        Vec3::new(self.pitch, self.yaw, self.roll)
    }

    pub fn with_angles(self, angles: Vec3) -> Self {
        Self {
            pitch: angles.x,
            yaw: angles.y,
            roll: angles.z,
            ..self
        }
    }

    pub fn fov(&self) -> f32 {
        self.fov
    }

    pub fn is_perspective(&self) -> bool {
        self.perspective
    }

    pub fn with_fov(self, radians: f32) -> Self {
        Self {
            fov: radians,
            ..self
        }
    }

    pub fn with_perspective(self, perspective: bool) -> Self {
        Self {
            perspective,
            ..self
        }
    }

    pub fn with_target(self, target: Vec3) -> Self {
        Self { target, ..self }
    }

    pub fn distance(&self) -> f32 {
        self.distance
    }

    pub fn with_distance(self, distance: f32) -> Self {
        Self { distance, ..self }
    }

    fn rotation(&self) -> Quat {
        Quat::from_euler(EulerRot::YXZ, self.yaw, self.pitch, self.roll)
    }

    pub fn placement(&self, mount: Option<Mat4>) -> Mat4 {
        let rotation = self.rotation();
        match mount {
            None => Mat4::from_rotation_translation(
                rotation,
                self.target + rotation * Vec3::new(0.0, 0.0, self.distance),
            ),
            Some(mount) => mount * Mat4::from_quat(rotation) * Mat4::from_translation(self.target),
        }
    }

    pub fn eye(&self, mount: Option<Mat4>) -> Vec3 {
        self.placement(mount).w_axis.truncate()
    }

    pub fn focus(&self, mount: Option<Mat4>) -> Vec3 {
        match mount {
            None => self.target,
            Some(mount) => (mount * Mat4::from_quat(self.rotation())).transform_point3(Vec3::new(
                self.target.x,
                self.target.y,
                0.0,
            )),
        }
    }

    fn reach(&self, mounted: bool) -> f32 {
        match mounted {
            false => self.distance.abs(),
            true => self.target.z.abs(),
        }
        .max(CLOSEST)
    }

    pub fn camera(&self, aspect: f32, mount: Option<Mat4>) -> Camera {
        let camera = Camera::default().view(self.placement(mount).inverse());
        if self.perspective {
            return camera.projection(perspective_reversed_infinite(self.fov, aspect, NEAREST));
        }
        let half_height = self.reach(mount.is_some()) * (self.fov * 0.5).tan();
        let half_width = half_height * aspect;
        camera.projection(orthographic_reversed(
            -half_width,
            half_width,
            -half_height,
            half_height,
            NEAREST,
            FARTHEST,
        ))
    }

    pub fn turn(&mut self, x: f32, y: f32) {
        self.yaw -= x * TURN_PER_PIXEL;
        self.pitch -= y * TURN_PER_PIXEL;
    }

    pub fn pan(&mut self, x: f32, y: f32, height: f32, mounted: bool) {
        let across = 2.0 * self.reach(mounted) * (self.fov * 0.5).tan() / height.max(1.0);
        let shift = Vec3::new(-x, y, 0.0) * across;
        self.target += match mounted {
            true => shift,
            false => self.rotation() * shift,
        };
    }

    pub fn dolly(&mut self, notches: f32, mounted: bool) {
        let scale = DOLLY_PER_NOTCH.powf(-notches);
        match mounted {
            true => self.target.z *= scale,
            false => {
                let reach = (self.distance.abs() * scale).max(CLOSEST);
                self.distance = reach.copysign(self.distance);
            }
        }
    }
}

impl Shot {
    pub fn keyed(&self, frame: u32, interpolation: VmdCameraInterpolation) -> VmdCameraFrame {
        VmdCameraFrame {
            frame,
            distance: -self.distance,
            target: self.target,
            rotation: -Vec3::new(self.pitch, self.yaw, self.roll),
            interpolation,
            angle: self.fov.to_degrees().round().clamp(1.0, 179.0) as u32,
            perspective: self.perspective,
        }
    }

    pub fn turn_about(&mut self, axis: MmdAxis, radians: f32) {
        match axis {
            MmdAxis::X => self.pitch += radians,
            MmdAxis::Y => self.yaw += radians,
            MmdAxis::Z => self.roll -= radians,
        }
    }

    pub fn slide_along(&mut self, axis: MmdAxis, units: f32, mounted: bool) {
        let slide = axis.slide(units);
        self.target += match mounted {
            true => slide,
            false => self.rotation() * slide,
        };
    }
}
