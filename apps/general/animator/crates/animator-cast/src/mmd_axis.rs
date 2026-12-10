use std::f32::consts::PI;
use std::sync::LazyLock;

use rikka_model::glam::{EulerRot, Mat3, Quat, Vec3};
use rikka_model::mmd::MMD_UNIT_SCALE;
use rikka_model::{Conversion, CoordinateSystem};

static INTO: LazyLock<Conversion> = LazyLock::new(|| {
    Conversion::new(
        CoordinateSystem::LEFT_HANDED_Y_UP,
        CoordinateSystem::CANONICAL,
        MMD_UNIT_SCALE,
    )
});

static OUT: LazyLock<Conversion> = LazyLock::new(|| {
    Conversion::new(
        CoordinateSystem::CANONICAL,
        CoordinateSystem::LEFT_HANDED_Y_UP,
        MMD_UNIT_SCALE.recip(),
    )
});

const GIMBAL: f32 = 1e-6;
const FLUSH_DEGREES: f32 = 1e-7;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MmdPlace {
    pub position: Vec3,
    pub angles: Vec3,
}

impl MmdPlace {
    pub fn of(translation: Vec3, rotation: Quat) -> Self {
        let turn = Mat3::from_quat(OUT.rotation(rotation));
        let (m12, m22) = (turn.x_axis.y, turn.y_axis.y);
        let (m31, m32, m33) = (turn.z_axis.x, turn.z_axis.y, turn.z_axis.z);
        let pitch = (-m32).clamp(-1.0, 1.0).asin();
        let mut yaw = m31.atan2(m33);
        let mut roll = m12.atan2(m22);
        if pitch.cos().abs() < GIMBAL {
            roll += if m12 <= 0.0 { -PI } else { PI };
            yaw += if m31 <= 0.0 { -PI } else { PI };
        }
        let degrees = |radians: f32| {
            let radians = if radians.abs() < GIMBAL { 0.0 } else { radians };
            let degrees = radians.to_degrees();
            if degrees.abs() < FLUSH_DEGREES {
                0.0
            } else {
                degrees
            }
        };
        Self {
            position: OUT.point(translation),
            angles: Vec3::new(degrees(pitch), -degrees(yaw), -degrees(roll)),
        }
    }

    pub fn point(position: Vec3) -> Vec3 {
        INTO.point(position)
    }

    pub fn turn(angles: Vec3) -> Quat {
        let radians = |degrees: f32| degrees.to_radians();
        let mmd = Quat::from_euler(
            EulerRot::YXZ,
            -radians(angles.y),
            radians(angles.x),
            -radians(angles.z),
        );
        INTO.rotation(mmd).normalize()
    }

    pub fn local(&self) -> (Vec3, Quat) {
        (Self::point(self.position), Self::turn(self.angles))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MmdAxis {
    X,
    Y,
    Z,
}

impl MmdAxis {
    fn unit(self) -> Vec3 {
        match self {
            Self::X => Vec3::X,
            Self::Y => Vec3::Y,
            Self::Z => Vec3::Z,
        }
    }

    pub fn turn(self, radians: f32) -> Quat {
        INTO.rotation(Quat::from_axis_angle(self.unit(), radians))
    }

    pub fn slide(self, units: f32) -> Vec3 {
        INTO.point(self.unit() * units)
    }

    pub fn letter(self) -> &'static str {
        match self {
            Self::X => "X",
            Self::Y => "Y",
            Self::Z => "Z",
        }
    }
}
