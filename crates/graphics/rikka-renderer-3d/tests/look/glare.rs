use rikka_renderer_3d::glam::Vec3;
use rikka_renderer_3d::{BuiltinEffect, EffectInstance};

use crate::look::canvas::{CENTER, Canvas, Paint, SIZE, Shape, chain};

fn at_1080p(pixels: f32) -> f32 {
    pixels * 1080.0 / SIZE as f32
}

#[test]
fn streaks_follow_their_rays() {
    let mut canvas = Canvas::new();
    let streaks = canvas.effect(BuiltinEffect::Streaks);
    let source = canvas.paint(Paint::new(Shape::Square, Vec3::splat(400.0)).extent(2.0));
    let instance = EffectInstance::new(streaks)
        .set("amount", 1.0)
        .set("count", rikka_renderer_3d::Value::Int(4))
        .set("angle", 0.0)
        .set("length", at_1080p(60.0));
    let shot = canvas.shoot(chain([source.into(), instance.into()]));
    for (x, y) in [(20, 0), (-20, 0), (0, 20), (0, -20)] {
        let along = shot.linear(CENTER + x, CENTER + y).y;
        let across = shot
            .linear(CENTER + (x + y) * 7 / 10, CENTER + (y - x) * 7 / 10)
            .y;
        assert!(
            along > 0.005 && along > 4.0 * across,
            "ray at {x},{y} is {along}, between rays {across}"
        );
    }
}
