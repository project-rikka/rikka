use std::hash::Hash;

use rikka_types::Color;
use rikka_ui::{Curve, PaintCtx};

pub(crate) fn fade_in(
    ctx: &mut PaintCtx<'_>,
    key: impl Hash + Copy,
    target: Option<Color>,
    curve: Curve,
) -> Option<Color> {
    if let Some(color) = target
        && !ctx.is_animating(key)
    {
        ctx.jump(key, color.with_alpha(0.0));
    }
    ctx.fade(key, target, curve)
}
