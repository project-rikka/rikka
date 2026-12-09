use rikka_model_core::glam::Vec3;
use rikka_model_core::{Axis, CoordinateSystem, Model, convert_coordinates};

use crate::anatomy::Anatomy;

const FACING: f32 = 0.866;
const TURNS: [Axis; 3] = [Axis::NegZ, Axis::X, Axis::NegX];

pub fn face_forward(model: &mut Model) -> bool {
    let standing = model.metadata.coordinates;
    if standing != CoordinateSystem::CANONICAL {
        return false;
    }
    let anatomy = Anatomy::recognize(model);
    if anatomy.humanoid().is_empty() || anatomy.humanoid().missing().next().is_some() {
        return false;
    }
    let Some(facing) = TURNS
        .into_iter()
        .find(|axis| axis.direction().dot(anatomy.forward()) >= FACING)
    else {
        return false;
    };
    let left = Vec3::Y.cross(facing.direction());
    let (Some(right), Some(forward)) = (axis_along(left), axis_along(-facing.direction())) else {
        return false;
    };
    model.metadata.coordinates = CoordinateSystem {
        right,
        up: Axis::Y,
        forward,
    };
    convert_coordinates(model, standing, 1.0);
    true
}

fn axis_along(direction: Vec3) -> Option<Axis> {
    [
        Axis::X,
        Axis::Y,
        Axis::Z,
        Axis::NegX,
        Axis::NegY,
        Axis::NegZ,
    ]
    .into_iter()
    .find(|axis| axis.direction().dot(direction) >= FACING)
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Facing {
    pub(crate) forward: Vec3,
    left: Vec3,
    midline: Vec3,
}

impl Facing {
    pub(crate) fn new(forward: Vec3, midline: Vec3) -> Facing {
        Facing {
            forward,
            left: Vec3::Y.cross(forward).normalize_or(Vec3::X),
            midline,
        }
    }

    pub(crate) fn lateral(&self, at: Vec3) -> f32 {
        (at - self.midline).dot(self.left)
    }

    pub(crate) fn place(&self, at: Vec3) -> Vec3 {
        let offset = at - self.midline;
        Vec3::new(offset.dot(self.left), offset.y, offset.dot(self.forward))
    }
}
