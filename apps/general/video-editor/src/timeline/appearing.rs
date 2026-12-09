use std::hash::Hash;

use rikka_app::prelude::*;
use rikka_ui::{Curve, motion};

const SETTLED: f32 = 0.002;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Band {
    pub(crate) left: f32,
    pub(crate) right: f32,
    pub(crate) shown: f32,
}

pub(crate) fn eased(
    ctx: &mut PaintCtx<'_>,
    key: impl Hash + Copy,
    toward: bool,
    begins: Option<bool>,
    curve: Curve,
) -> f32 {
    let rest = f32::from(u8::from(toward));
    if !ctx.is_animating(key) {
        match begins {
            Some(from) => ctx.jump(key, f32::from(u8::from(from))),
            None => return rest,
        }
    }
    let progress = ctx.progress(key, toward, curve, curve);
    if (progress - rest).abs() < SETTLED {
        ctx.restart(key);
        return rest;
    }
    progress
}

pub(crate) fn band(
    ctx: &mut PaintCtx<'_>,
    key: &'static str,
    span: Option<(f32, f32)>,
) -> Option<Band> {
    let shown = ctx.progress((key, "shown"), span.is_some(), motion::HOVER, motion::HOVER);
    let left = ctx.hold((key, "left"), span.map(|span| span.0), motion::DRAG);
    let right = ctx.hold((key, "right"), span.map(|span| span.1), motion::DRAG);
    match (left, right) {
        (Some(left), Some(right)) if shown > 0.0 => Some(Band { left, right, shown }),
        _ => None,
    }
}

pub(crate) fn tinted(
    ctx: &mut PaintCtx<'_>,
    key: impl Hash + Copy,
    color: Color,
    rest: Color,
) -> Color {
    if !ctx.is_animating(key) {
        if color == rest {
            return color;
        }
        ctx.jump(key, rest);
    }
    ctx.animate_curve(key, color, motion::COLOR)
}
