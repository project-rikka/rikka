use glam::Vec3;
use glam::camera::rh::view::look_at_mat4;
use rikka_model::Bounds;
use rikka_renderer_3d::{Camera, orthographic_reversed};

const FIELD_OF_VIEW: f32 = 0.6;
const YAW: f32 = 0.35;
const TILT: f32 = 0.1;
const MARGIN: f32 = 1.1;
const NEAREST: f32 = 0.05;
const FARTHEST: f32 = 40.0;
const PITCH_LIMIT: f32 = std::f32::consts::FRAC_PI_2 - 1e-4;
const TURN_PER_PIXEL: f32 = 0.008;
const DOLLY_PER_NOTCH: f32 = 1.15;
const DEPTH: f32 = 60.0;

/// A side to look from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Look {
    Front,
    Back,
    Left,
    Right,
    Top,
    Bottom,
}

impl Look {
    fn angles(self) -> (f32, f32) {
        use std::f32::consts::{FRAC_PI_2, PI};
        match self {
            Look::Front => (0.0, 0.0),
            Look::Back => (PI, 0.0),
            Look::Left => (FRAC_PI_2, 0.0),
            Look::Right => (-FRAC_PI_2, 0.0),
            Look::Top => (0.0, PITCH_LIMIT),
            Look::Bottom => (0.0, -PITCH_LIMIT),
        }
    }
}

/// A camera that looks at one place from around it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Orbit {
    target: Vec3,
    yaw: f32,
    pitch: f32,
    distance: f32,
    radius: f32,
    is_flat: bool,
}

impl Default for Orbit {
    fn default() -> Orbit {
        Orbit::framing(Bounds {
            min: Vec3::splat(-0.5),
            max: Vec3::splat(0.5),
        })
    }
}

impl Orbit {
    pub(crate) fn framing(bounds: Bounds) -> Orbit {
        let radius = bounds.radius().max(1e-3);
        Orbit {
            target: bounds.center(),
            yaw: YAW,
            pitch: TILT,
            distance: radius / (FIELD_OF_VIEW * 0.5).sin() * MARGIN,
            radius,
            is_flat: false,
        }
    }

    /// Looks from a side, without perspective.
    pub(crate) fn look(&mut self, look: Look) {
        (self.yaw, self.pitch) = look.angles();
        self.is_flat = true;
    }

    pub(crate) fn distance(&self) -> f32 {
        self.distance
    }

    pub(crate) fn is_flat(&self) -> bool {
        self.is_flat
    }

    pub(crate) fn flatten(&mut self, is_flat: bool) {
        self.is_flat = is_flat;
    }

    /// Looks at another place from where it looks now.
    pub(crate) fn frame(&mut self, bounds: Bounds) {
        self.look_like(&Orbit::framing(bounds));
    }

    /// Looks at what another one looks at, from the same distance.
    pub(crate) fn look_like(&mut self, other: &Orbit) {
        self.target = other.target;
        self.distance = other.distance;
    }

    pub(crate) fn turn(&mut self, x: f32, y: f32) {
        self.yaw -= x * TURN_PER_PIXEL;
        self.pitch = (self.pitch + y * TURN_PER_PIXEL).clamp(-PITCH_LIMIT, PITCH_LIMIT);
    }

    pub(crate) fn pan(&mut self, x: f32, y: f32, height: f32) {
        let across = 2.0 * self.distance * (FIELD_OF_VIEW * 0.5).tan() / height.max(1.0);
        let facing = self.facing();
        let right = Vec3::Y.cross(facing).normalize_or(Vec3::X);
        self.target += (right * -x + facing.cross(right) * y) * across;
    }

    pub(crate) fn dolly(&mut self, notches: f32) {
        self.distance = (self.distance * DOLLY_PER_NOTCH.powf(-notches))
            .clamp(self.radius * NEAREST, self.radius * FARTHEST);
    }

    pub(crate) fn camera(&self, aspect: f32) -> Camera {
        if self.is_flat {
            let above = self.distance * (FIELD_OF_VIEW * 0.5).tan();
            let far = (self.radius * DEPTH).max(self.distance * 2.0);
            let eye = self.target + self.facing() * far * 0.5;
            return Camera {
                view: look_at_mat4(eye, self.target, Vec3::Y),
                projection: orthographic_reversed(
                    -above * aspect,
                    above * aspect,
                    -above,
                    above,
                    0.0,
                    far,
                ),
            };
        }
        Camera::look_at(
            self.target + self.facing() * self.distance,
            self.target,
            Vec3::Y,
            FIELD_OF_VIEW,
            aspect,
            self.radius * 0.01,
        )
    }

    fn facing(&self) -> Vec3 {
        let (pitch, yaw) = (self.pitch, self.yaw);
        Vec3::new(
            pitch.cos() * yaw.sin(),
            pitch.sin(),
            pitch.cos() * yaw.cos(),
        )
    }
}
