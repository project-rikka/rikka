use animator_stage::PropFrame;
use rikka_app::prelude::*;

use crate::prop::gizmo::{PropGizmo, rig};
use crate::rig::{Handles, paint_rig};

pub(crate) fn paint(ctx: &mut PaintCtx<'_>, frame: &PropFrame, rect: Rect, gizmo: &PropGizmo) {
    paint_rig(ctx, &rig(frame, rect), rect, gizmo.lit(), Handles::ALL);
}
