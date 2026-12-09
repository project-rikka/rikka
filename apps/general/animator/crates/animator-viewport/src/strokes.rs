use animator_stage::Lens;
use rikka_app::prelude::*;
use rikka_model::glam::Vec3;

pub(crate) const AXIS_TINTS: [Color; 3] = [
    Color::rgb(0.95, 0.35, 0.38),
    Color::rgb(0.45, 0.85, 0.35),
    Color::rgb(0.35, 0.55, 1.0),
];
pub(crate) const FREE_TINT: Color = Color::rgb(0.95, 0.95, 0.95);

const LINE: f32 = 1.4;
const LINE_STEP: f32 = 0.7;
pub(crate) const RING_POINTS: usize = 32;

pub(crate) fn basis(axis: Vec3) -> (Vec3, Vec3) {
    let across = axis.any_orthonormal_vector();
    (across, axis.cross(across))
}

pub(crate) fn on_circle(
    centre: Vec3,
    (across, beside): (Vec3, Vec3),
    radius: f32,
    turn: f32,
) -> Vec3 {
    centre + (across * turn.cos() + beside * turn.sin()) * radius
}

pub(crate) fn ring(
    ctx: &mut PaintCtx<'_>,
    lens: &Lens,
    centre: Vec3,
    axis: Vec3,
    radius: f32,
    tint: Color,
) {
    let plane = basis(axis.normalize_or(Vec3::Y));
    let points = (0..=RING_POINTS).map(|step| {
        let turn = std::f32::consts::TAU * step as f32 / RING_POINTS as f32;
        on_circle(centre, plane, radius, turn)
    });
    polyline(ctx, lens, points, tint);
}

pub(crate) fn polyline(
    ctx: &mut PaintCtx<'_>,
    lens: &Lens,
    points: impl IntoIterator<Item = Vec3>,
    tint: Color,
) {
    let mut previous: Option<Point> = None;
    for point in points {
        let projected = lens.project(point);
        if let (Some(from), Some(to)) = (previous, projected) {
            line(ctx, from, to, tint);
        }
        previous = projected;
    }
}

pub(crate) fn to_segment(at: Point, from: Point, to: Point) -> f32 {
    let along = to - from;
    let length = along.x * along.x + along.y * along.y;
    if length <= f32::EPSILON {
        return at.distance(from);
    }
    let share = (((at.x - from.x) * along.x + (at.y - from.y) * along.y) / length).clamp(0.0, 1.0);
    at.distance(from + along * share)
}

pub(crate) fn line(ctx: &mut PaintCtx<'_>, from: Point, to: Point, tint: Color) {
    let step = (LINE * LINE_STEP).max(0.5);
    let steps = (from.distance(to) / step).ceil().max(1.0) as usize;
    for at in 0..=steps {
        let along = at as f32 / steps as f32;
        ctx.draw_circle(from + (to - from) * along, LINE * 0.5, tint);
    }
}
