use rikka_renderer::Renderer;
use rikka_renderer_3d::{Frame, MaterialTemplate};

use crate::support::pixels;

pub(crate) fn encoded(linear: f32) -> i32 {
    let c = linear.clamp(0.0, 1.0);
    let srgb = match c <= 0.003_130_8 {
        true => c * 12.92,
        false => 1.055 * c.powf(1.0 / 2.4) - 0.055,
    };
    (srgb * 255.0).round() as i32
}

pub(crate) fn near(found: [i32; 3], expected: [i32; 3], tolerance: i32) -> bool {
    found
        .iter()
        .zip(expected)
        .all(|(found, expected)| (found - expected).abs() <= tolerance)
}

pub(crate) fn built(
    renderer: &mut Renderer,
    frame: &Frame,
    template: &MaterialTemplate,
) -> Vec<u8> {
    rikka_test_renderer_3d::built(template, || pixels(renderer, frame))
}
