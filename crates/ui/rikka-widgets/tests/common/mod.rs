mod shown;
mod wakes;

pub(crate) use shown::Shown;
pub(crate) use wakes::{Wakes, wakes};

use rikka_test_renderer::TestRenderer;
use rikka_types::Color;

pub(crate) fn renderer() -> TestRenderer {
    rikka_test_renderer::renderer("rikka-ui-test").expect("no Vulkan 1.3 device")
}

pub(crate) fn pixel(pixels: &[u8], stride: usize, x: usize, y: usize) -> (u8, u8, u8, u8) {
    let i = (y * stride + x) * 4;
    (pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3])
}

pub(crate) const UNCOVERED: Color = Color::rgb(1.0, 0.0, 0.0);
