use glam::{Vec2, Vec3};
use modeler_session::Hold;
use rikka_app::prelude::*;
use rikka_spatial::View;

use crate::tool::Tool;

const ARM: f32 = 84.0;
const START: f32 = 0.22;
const RING: f32 = 92.0;
const PLANE: f32 = 0.36;
const REACH: f32 = 9.0;
const TIP: f32 = 5.0;
const TIP_LIT: f32 = 7.0;
const CENTRE: f32 = 7.0;
const LINE: f32 = 2.5;
const IDLE: f32 = 0.78;
const STEPS: usize = 48;
const TINTS: [Color; 3] = [
    Color::rgb(0.95, 0.35, 0.38),
    Color::rgb(0.45, 0.85, 0.35),
    Color::rgb(0.35, 0.55, 1.0),
];
const FREE: Color = Color::rgb(0.95, 0.95, 0.95);

/// The handles around what is picked.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Gizmo {
    pub(crate) tool: Tool,
    pub(crate) pivot: Vec3,
    /// Everything lies in the plane of x and y.
    pub(crate) is_flat: bool,
}

/// A handle: everything at once, or what it holds to.
pub(crate) type Handle = Option<Hold>;

fn axis(index: usize) -> Vec3 {
    [Vec3::X, Vec3::Y, Vec3::Z][index]
}

fn from_segment(at: Vec2, start: Vec2, end: Vec2) -> f32 {
    let along = end - start;
    let share = (at - start).dot(along) / along.length_squared().max(1e-6);
    at.distance(start + along * share.clamp(0.0, 1.0))
}

impl Gizmo {
    fn arms(&self) -> std::ops::Range<usize> {
        match self.is_flat {
            true => 0..2,
            false => 0..3,
        }
    }

    /// The axes that are turned around, and that planes stand across.
    fn normals(&self) -> std::ops::Range<usize> {
        match self.is_flat {
            true => 2..3,
            false => 0..3,
        }
    }

    /// The length of a point of the screen where the pivot is.
    fn unit(&self, view: &View) -> Option<f32> {
        let seen = view.project(self.pivot)?;
        let here = view.unproject(seen.position, seen.depth)?;
        let beside = view.unproject(seen.position + Vec2::X, seen.depth)?;
        Some(here.distance(beside).max(1e-7))
    }

    fn line(&self, view: &View, points: impl Iterator<Item = Vec3>) -> Vec<Vec2> {
        points
            .filter_map(|point| Some(view.project(point)?.position))
            .collect()
    }

    fn ring(&self, view: &View, index: usize) -> Vec<Vec2> {
        let Some(unit) = self.unit(view) else {
            return Vec::new();
        };
        let (one, other) = (axis((index + 1) % 3), axis((index + 2) % 3));
        let points = (0..=STEPS).map(|step| {
            let (sin, cos) = (std::f32::consts::TAU * step as f32 / STEPS as f32).sin_cos();
            self.pivot + (one * cos + other * sin) * RING * unit
        });
        self.line(view, points)
    }

    fn arm(&self, view: &View, index: usize) -> Option<[Vec2; 2]> {
        let reach = axis(index) * ARM * self.unit(view)?;
        let ends = [self.pivot + reach * START, self.pivot + reach];
        let [start, end] = ends.map(|end| view.project(end).map(|seen| seen.position));
        Some([start?, end?])
    }

    fn plane(&self, view: &View, normal: usize) -> Option<Vec2> {
        let reach = ARM * PLANE * self.unit(view)?;
        let middle = self.pivot + (axis((normal + 1) % 3) + axis((normal + 2) % 3)) * reach;
        Some(view.project(middle)?.position)
    }

    pub(crate) fn hit(&self, view: &View, at: Vec2) -> Option<Handle> {
        let centre = view.project(self.pivot)?.position;
        if self.tool != Tool::Turn && centre.distance(at) <= CENTRE + 2.0 {
            return Some(None);
        }
        if self.tool == Tool::Turn {
            let away = |index: usize| {
                let ring = self.ring(view, index);
                let pairs = ring.windows(2);
                pairs
                    .map(|pair| from_segment(at, pair[0], pair[1]))
                    .fold(f32::INFINITY, f32::min)
            };
            let nearest = self.normals().map(|index| (index, away(index)));
            return nearest
                .filter(|(_, away)| *away <= REACH)
                .min_by(|one, other| one.1.total_cmp(&other.1))
                .map(|(index, _)| Some(Hold::Axis(index)));
        }
        let plane = self.normals().find(|&normal| {
            self.plane(view, normal)
                .is_some_and(|middle| middle.distance(at) <= REACH)
        });
        if let Some(normal) = plane {
            return Some(Some(Hold::Plane(normal)));
        }
        self.arms()
            .filter_map(|index| {
                let [start, end] = self.arm(view, index)?;
                Some((index, from_segment(at, start, end)))
            })
            .filter(|(_, away)| *away <= REACH)
            .min_by(|one, other| one.1.total_cmp(&other.1))
            .map(|(index, _)| Some(Hold::Axis(index)))
    }

    pub(crate) fn paint(&self, ctx: &mut PaintCtx<'_>, view: &View, lit: Option<Handle>) {
        let origin = ctx.bounds().origin;
        let on = |at: Vec2| Point::new(origin.x + at.x, origin.y + at.y);
        let tint = |handle: Handle, base: Color| match lit == Some(handle) {
            true => base,
            false => base.scale_alpha(IDLE),
        };
        for (index, base) in TINTS.into_iter().enumerate() {
            let color = tint(Some(Hold::Axis(index)), base);
            if self.tool == Tool::Turn {
                let ring = self.normals().contains(&index);
                for pair in self.ring(view, index).windows(2).filter(|_| ring) {
                    ctx.draw_segment(on(pair[0]), on(pair[1]), LINE, color);
                }
                continue;
            }
            if self.normals().contains(&index)
                && let Some(middle) = self.plane(view, index)
            {
                let color = tint(Some(Hold::Plane(index)), base);
                ctx.draw_circle(on(middle), TIP, color);
            }
            let arm = self.arms().contains(&index).then(|| self.arm(view, index));
            let Some([start, end]) = arm.flatten() else {
                continue;
            };
            let tip = match lit == Some(Some(Hold::Axis(index))) {
                true => TIP_LIT,
                false => TIP,
            };
            ctx.draw_segment(on(start), on(end), LINE, color);
            ctx.draw_circle(on(end), tip, color);
        }
        if self.tool != Tool::Turn
            && let Some(centre) = view.project(self.pivot)
        {
            ctx.draw_circle(on(centre.position), CENTRE, tint(None, FREE));
        }
    }
}
