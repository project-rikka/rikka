use rikka_renderer_3d::glam::Vec3;
use rikka_renderer_3d::{BuiltinEffect, EffectInstance};

use crate::look::canvas::{CENTER, Canvas, Paint, SIZE, Shape, chain};

const REFERENCE_HEIGHT: f32 = 1080.0;

fn at_1080p(pixels: f32) -> f32 {
    pixels * REFERENCE_HEIGHT / SIZE as f32
}

struct Moments {
    energy: f32,
    center: (f32, f32),
    sigma: f32,
}

fn moments(shot: &crate::look::canvas::Shot, reach: i32) -> Moments {
    let mut energy = 0.0;
    let mut first = (0.0, 0.0);
    let window = (CENTER - reach).max(0)..(CENTER + reach + 1).min(SIZE as i32);
    for y in window.clone() {
        for x in window.clone() {
            let value = shot.linear(x, y).y;
            energy += value;
            first.0 += value * x as f32;
            first.1 += value * y as f32;
        }
    }
    let center = (first.0 / energy, first.1 / energy);
    let mut second = 0.0;
    for y in window.clone() {
        for x in window.clone() {
            let value = shot.linear(x, y).y;
            let (dx, dy) = (x as f32 - center.0, y as f32 - center.1);
            second += value * (dx * dx + dy * dy);
        }
    }
    Moments {
        energy,
        center,
        sigma: (second / energy / 2.0).sqrt(),
    }
}

#[test]
fn gaussian_blur_spreads_an_impulse_with_its_sigma_and_keeps_its_energy() {
    let mut canvas = Canvas::new();
    let blur = canvas.effect(BuiltinEffect::GaussianBlur);
    for sigma in [1.5_f32, 6.0, 20.0] {
        let energy = 0.6 * std::f32::consts::TAU * sigma * sigma;
        let impulse = canvas.paint(Paint::new(Shape::Impulse, Vec3::splat(energy)));
        let blurred = EffectInstance::new(blur).set("radius", at_1080p(sigma));
        let shot = canvas.shoot(chain([impulse.into(), blurred.into()]));
        let found = moments(&shot, (sigma * 4.5).ceil() as i32 + 2);
        assert!(
            (found.energy / energy - 1.0).abs() < 0.06,
            "σ {sigma}: energy {} instead of {energy}",
            found.energy
        );
        assert!(
            (found.center.0 - CENTER as f32).abs() < 0.35
                && (found.center.1 - CENTER as f32).abs() < 0.35,
            "σ {sigma}: centred at {:?}",
            found.center
        );
        assert!(
            (found.sigma / sigma - 1.0).abs() < 0.08,
            "σ {sigma}: measured σ {}",
            found.sigma
        );
    }
}

fn lit_run(shot: &crate::look::canvas::Shot, vertical: bool) -> i32 {
    (0..SIZE as i32)
        .filter(|&at| {
            let (x, y) = match vertical {
                true => (CENTER, at),
                false => (at, CENTER),
            };
            shot.linear(x, y).y > 0.5
        })
        .count() as i32
}

#[test]
fn dilate_grows_and_erode_shrinks_by_the_distance() {
    let mut canvas = Canvas::new();
    let morph = canvas.effect(BuiltinEffect::DilateErode);
    for (side, distance) in [(8.0, 10.0), (40.0, -10.0)] {
        let square = canvas.paint(Paint::new(Shape::Square, Vec3::ONE).extent(side));
        let instance = EffectInstance::new(morph)
            .set("distance", at_1080p(distance))
            .set("feather", 0.0);
        let shot = canvas.shoot(chain([square.into(), instance.into()]));
        let expected = side as i32 + 2 * distance as i32;
        for vertical in [false, true] {
            let run = lit_run(&shot, vertical);
            assert!(
                (run - expected).abs() <= 2,
                "{side} px square changed by {distance}: {run} px instead of {expected}"
            );
        }
    }
}
