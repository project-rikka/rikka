use std::f32::consts::FRAC_PI_2;

use rikka_model_core::glam::{Mat4, Quat, Vec3};
use rikka_model_core::{Bounds, Model};
use rikka_physics_tailor::{Obstacles, VertexKey};

use crate::grip::hold;
use crate::scenery::surface_under;

pub(crate) const FLOOR: f32 = 0.0;
pub const CLEARANCE: f32 = 0.02;
const SAMPLES: usize = 9;
const MARGIN: f32 = 0.1;
const BELOW_FLOOR: f32 = 0.05;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seating {
    Hang { grip: Mat4 },
    Lay { centre: Vec3, turn: f32 },
    Drop { world: Mat4 },
    Keep { world: Mat4 },
}

impl Seating {
    #[must_use]
    pub fn neighbourhood(&self, rest: &Bounds) -> Bounds {
        let extent = rest.longest().max(MARGIN);
        let reach = extent + MARGIN;
        let around = |centre: Vec3, low: f32, high: f32| Bounds {
            min: Vec3::new(centre.x - reach, low, centre.z - reach),
            max: Vec3::new(centre.x + reach, high, centre.z + reach),
        };
        match *self {
            Self::Hang { grip } => {
                let at = grip.w_axis.truncate();
                around(at, at.y - extent - MARGIN, at.y + MARGIN)
            }
            Self::Lay { centre, .. } => around(centre, FLOOR - BELOW_FLOOR, centre.y + MARGIN),
            Self::Drop { world } | Self::Keep { world } => {
                let at = world.w_axis.truncate();
                around(at, FLOOR - BELOW_FLOOR, at.y + extent + MARGIN)
            }
        }
    }

    #[must_use]
    pub fn seat(&self, rest: &Model, pins: &[VertexKey], obstacles: &Obstacles) -> Mat4 {
        let points = rest
            .meshes
            .first()
            .map_or(&[][..], |mesh| mesh.vertices.positions.as_slice());
        match *self {
            Self::Hang { grip } => {
                let held = hold(rest, pins).map_or_else(
                    || Vec3::new(0.0, rest.bounds().max.y, 0.0),
                    |hold| Vec3::new(hold.centre.x, hold.top, hold.centre.z),
                );
                grip * Mat4::from_translation(-held)
            }
            Self::Lay { centre, turn } => {
                let turned = Quat::from_rotation_y(turn) * lying();
                let placed: Vec<Vec3> = points.iter().map(|at| turned * *at).collect();
                let footprint = Bounds::from_points(placed.iter().copied());
                let shift = Vec3::new(
                    centre.x - footprint.center().x,
                    0.0,
                    centre.z - footprint.center().z,
                );
                let surface = surface(obstacles, &footprint, shift, centre.y);
                let lift = surface + CLEARANCE - footprint.min.y;
                Mat4::from_rotation_translation(turned, shift + Vec3::Y * lift)
            }
            Self::Drop { world } => {
                let placed =
                    Bounds::from_points(points.iter().map(|at| world.transform_point3(*at)));
                let surface = surface(obstacles, &placed, Vec3::ZERO, placed.max.y);
                let lift = (surface + CLEARANCE - placed.min.y).max(0.0);
                Mat4::from_translation(Vec3::Y * lift) * world
            }
            Self::Keep { world } => world,
        }
    }
}

#[must_use]
pub(crate) fn lying() -> Quat {
    Quat::from_rotation_x(-FRAC_PI_2)
}

fn surface(obstacles: &Obstacles, footprint: &Bounds, shift: Vec3, ceiling: f32) -> f32 {
    let step = |axis: usize, sample: usize| {
        let (low, high) = (footprint.min[axis], footprint.max[axis]);
        low + (high - low) * sample as f32 / (SAMPLES - 1) as f32 + shift[axis]
    };
    (0..SAMPLES)
        .flat_map(|row| (0..SAMPLES).map(move |column| (step(0, column), step(2, row))))
        .filter_map(|(x, z)| surface_under(obstacles, x, z, ceiling))
        .fold(FLOOR, f32::max)
}
