use rikka_renderer_3d::glam::Vec3;
use rikka_renderer_3d::{Composite, Operation, Tone, ToneCurve, Tonemap};

use crate::look::canvas::{CENTER, Canvas, Paint, Shape, encode};

fn flat(canvas: &Canvas, color: Vec3) -> Operation {
    canvas.paint(Paint::new(Shape::Flat, color)).into()
}

fn mapped(
    canvas: &mut Canvas,
    color: Vec3,
    operations: Vec<Operation>,
    tonemap: Tonemap,
) -> [u8; 3] {
    let mut composite = Composite::new();
    composite.push(flat(canvas, color));
    for operation in operations {
        composite.push(operation);
    }
    composite.push(tonemap);
    canvas.shoot(composite).rgb(CENTER, CENTER)
}

fn close(found: [u8; 3], expected: Vec3, tolerance: f32) -> bool {
    found
        .iter()
        .zip(expected.to_array())
        .all(|(&found, expected)| (f32::from(found) - encode(expected)).abs() <= tolerance)
}

fn hable(x: f32) -> f32 {
    let partial = |x: f32| {
        let (a, b, c, d, e, f) = (0.15, 0.50, 0.10, 0.20, 0.02, 0.30);
        (x * (a * x + c * b) + d * e) / (x * (a * x + b) + d * f) - e / f
    };
    partial(2.0 * x) / partial(11.2)
}

fn lottes(x: f32) -> f32 {
    let (contrast, shoulder, white, middle_in, middle_out) =
        (1.6_f32, 0.977_f32, 8.0_f32, 0.18_f32, 0.267_f32);
    let white_a = white.powf(contrast);
    let middle_a = middle_in.powf(contrast);
    let white_ad = white_a.powf(shoulder);
    let middle_ad = middle_a.powf(shoulder);
    let denominator = (white_ad - middle_ad) * middle_out;
    let b = (-middle_a + white_a * middle_out) / denominator;
    let c = (white_ad * middle_a - white_a * middle_ad * middle_out) / denominator;
    x.powf(contrast) / (x.powf(contrast * shoulder) * b + c)
}

fn khronos_neutral(x: f32) -> f32 {
    let start = 0.8 - 0.04;
    let desaturation = 0.15;
    let offset = match x < 0.08 {
        true => x - 6.25 * x * x,
        false => 0.04,
    };
    let x = x - offset;
    if x < start {
        return x;
    }
    let d = 1.0 - start;
    let peak = 1.0 - d * d / (x + d - start);
    let g = 1.0 - 1.0 / (desaturation * (x - peak) + 1.0);
    let scaled = x * peak / x;
    scaled + (peak - scaled) * g
}

fn uchimura(x: f32, curve: ToneCurve) -> f32 {
    let (peak, slope, toe_end, length, power) = (
        curve.peak,
        curve.contrast,
        curve.toe,
        curve.linear,
        curve.toe_power,
    );
    let span = (peak - toe_end) * length / slope;
    let shoulder_start = toe_end + span;
    let floor = toe_end + slope * span;
    let rate = -(slope * peak / (peak - floor)) / peak;
    let smooth = |t: f32| t * t * (3.0 - 2.0 * t);
    let toe_weight = 1.0 - smooth((x / toe_end).clamp(0.0, 1.0));
    let shoulder_weight = if x >= shoulder_start { 1.0 } else { 0.0 };
    let linear_weight = 1.0 - toe_weight - shoulder_weight;
    let toe = toe_end * (x / toe_end).powf(power);
    let shoulder = peak - (peak - floor) * (rate * (x - shoulder_start)).exp();
    let straight = toe_end + slope * (x - toe_end);
    toe * toe_weight + straight * linear_weight + shoulder * shoulder_weight
}

#[test]
fn tone_curves_hit_their_reference_values() {
    let mut canvas = Canvas::new();
    let curve = ToneCurve {
        peak: 1.0,
        contrast: 1.3,
        toe: 0.15,
        linear: 0.3,
        toe_power: 1.6,
    };
    let cases: [(Tonemap, &dyn Fn(f32) -> f32); 5] = [
        (Tonemap::new(Tone::Hable), &hable),
        (Tonemap::new(Tone::Reinhard), &|x| x / (1.0 + x)),
        (Tonemap::new(Tone::Lottes), &lottes),
        (Tonemap::new(Tone::Neutral), &khronos_neutral),
        (
            Tonemap {
                curve,
                ..Tonemap::new(Tone::Custom)
            },
            &move |x| uchimura(x, curve),
        ),
    ];
    for (tonemap, reference) in cases {
        for x in [0.05_f32, 0.18, 0.7, 3.0] {
            let found = mapped(&mut canvas, Vec3::splat(x), Vec::new(), tonemap);
            let expected = Vec3::splat(reference(x).clamp(0.0, 1.0));
            assert!(
                close(found, expected, 1.5),
                "{:?} at {x}: {found:?} instead of {}",
                tonemap.tone,
                encode(expected.x)
            );
        }
    }
}
