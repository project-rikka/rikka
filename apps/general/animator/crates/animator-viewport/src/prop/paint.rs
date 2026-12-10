use animator_stage::PropFrame;
use animator_ui::disc;
use rikka_app::prelude::*;

use crate::prop::gizmo::PropGizmo;
use crate::prop::rig::{Part, Rig};
use crate::strokes::{AXIS_TINTS, FREE_TINT, line, polyline};

const IDLE: f32 = 0.7;
const TIP: f32 = 4.0;
const TIP_LIT: f32 = 5.5;
const CENTRE: f32 = 5.0;
const OUTLINE: f32 = 1.5;
const HALO: f32 = 1.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Handles {
    All,
    Rings,
    Arrows,
}

impl Handles {
    fn rings(self) -> bool {
        matches!(self, Self::All | Self::Rings)
    }

    fn arrows(self) -> bool {
        matches!(self, Self::All | Self::Arrows)
    }
}

pub(crate) fn paint(ctx: &mut PaintCtx<'_>, frame: &PropFrame, rect: Rect, gizmo: &PropGizmo) {
    paint_rig(ctx, &Rig::new(frame, rect), rect, gizmo.lit(), Handles::All);
}

pub(crate) fn paint_rig(
    ctx: &mut PaintCtx<'_>,
    rig: &Rig,
    rect: Rect,
    lit: Option<Part>,
    handles: Handles,
) {
    let tint = |part: Part, base: Color| match lit == Some(part) {
        true => base,
        false => base.scale_alpha(IDLE),
    };
    ctx.clipped(rect, |ctx| {
        for (axis, base) in AXIS_TINTS.into_iter().enumerate() {
            if handles.rings() {
                polyline(ctx, &rig.lens, rig.ring(axis), tint(Part::Ring(axis), base));
            }
            if handles.arrows() {
                let corners = rig.plane_corners(axis);
                let points = corners.iter().chain(corners.first()).copied();
                polyline(ctx, &rig.lens, points, tint(Part::Plane(axis), base));
            }
        }
        if !handles.arrows() {
            return;
        }
        let Some(centre) = rig.lens.project(rig.origin) else {
            return;
        };
        for (axis, base) in AXIS_TINTS.into_iter().enumerate() {
            let Some(end) = rig.lens.project(rig.arm(axis)) else {
                continue;
            };
            let colour = tint(Part::Axis(axis), base);
            line(ctx, centre, end, colour);
            let size = match lit == Some(Part::Axis(axis)) {
                true => TIP_LIT,
                false => TIP,
            };
            ctx.draw_quad(disc(end, size).fill(colour));
        }
        ctx.draw_quad(disc(centre, CENTRE + HALO).fill(Color::BLACK.scale_alpha(0.35)));
        ctx.draw_quad(
            disc(centre, CENTRE)
                .fill(tint(Part::Free, FREE_TINT).scale_alpha(0.6))
                .stroke(OUTLINE, tint(Part::Free, FREE_TINT)),
        );
    });
}
