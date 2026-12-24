use std::sync::Arc;

use glam::{Vec2, Vec3};
use modeler_paint::{Spot, Surface};
use modeler_session::Ground;
use rikka_app::prelude::*;
use rikka_spatial::View as Projection;

const SHADOW: f32 = 3.0;
const LINE: f32 = 1.2;
const ALPHA: f32 = 0.7;

/// A brush over a surface.
#[derive(Clone, Debug)]
pub(crate) struct Tip {
    pub(crate) surface: Arc<Surface>,
    pub(crate) ground: Ground,
    pub(crate) radius: f32,
}

impl Tip {
    pub(crate) fn paint(&self, ctx: &mut PaintCtx<'_>, view: &Projection, at: Vec2) {
        let Some(spot) = spot(self.ground, &self.surface, view, at) else {
            return;
        };
        let origin = ctx.bounds().origin;
        let on = |at: Vec2| Point::new(origin.x + at.x, origin.y + at.y);
        let ring = ring(self.ground, &self.surface, view, &spot, self.radius);
        for (width, color) in [(SHADOW, Color::BLACK), (LINE, Color::WHITE)] {
            for pair in ring.windows(2) {
                ctx.draw_segment(on(pair[0]), on(pair[1]), width, color.scale_alpha(ALPHA));
            }
        }
    }
}

/// Where the pointer touches the surface.
pub(crate) fn spot(ground: Ground, surface: &Surface, view: &Projection, at: Vec2) -> Option<Spot> {
    let ray = view.pick_ray(at)?;
    match ground {
        Ground::Model => surface.hit(&ray),
        Ground::Layout => {
            let away = ray.origin().z / -ray.direction().z;
            surface.at_uv(ray.at(away).truncate())
        }
    }
}

/// The outline of a dab as it lies on the surface.
pub(crate) fn ring(
    ground: Ground,
    surface: &Surface,
    view: &Projection,
    spot: &Spot,
    radius: f32,
) -> Vec<Vec2> {
    const SIDES: usize = 48;
    let (middle, across, up, radius) = match ground {
        Ground::Model => {
            let (across, up) = spot.normal.any_orthonormal_pair();
            (spot.at, across, up, radius)
        }
        Ground::Layout => {
            let radius = radius * surface.density(spot);
            (spot.uv.extend(0.0), Vec3::X, Vec3::Y, radius)
        }
    };
    (0..=SIDES)
        .filter_map(|step| {
            let (sin, cos) = (std::f32::consts::TAU * step as f32 / SIDES as f32).sin_cos();
            let at = middle + (across * cos + up * sin) * radius;
            Some(view.project(at)?.position)
        })
        .collect()
}
