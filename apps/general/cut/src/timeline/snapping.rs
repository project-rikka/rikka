use rikka_app::prelude::*;
use rikka_ui::motion;

use crate::timeline::scale::Scale;

const LINE: f32 = 1.5;
const SHOWN: &str = "snap-shown";
const AT: &str = "snap-at";

pub(crate) fn paint(ctx: &mut PaintCtx<'_>, bounds: Rect, scale: &Scale, snapped: Option<i64>) {
    let shown = ctx.progress(SHOWN, snapped.is_some(), motion::HOVER, motion::HOVER);
    let at = snapped.map(|frame| scale.x_of(frame as f64));
    let Some(at) = ctx.hold(AT, at, motion::DRAG).filter(|_| shown > 0.0) else {
        return;
    };
    ctx.draw_quad(
        Quad::new(Rect::new(
            bounds.x() + at - LINE / 2.0,
            bounds.y(),
            LINE,
            bounds.height(),
        ))
        .fill(palette().warning.scale_alpha(shown)),
    );
}
