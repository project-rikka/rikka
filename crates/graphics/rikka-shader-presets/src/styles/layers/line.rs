use rikka_shader_graph::Builder;

use super::{Bundle, Control, Layer, Wires};
use crate::styles::kit;

pub(super) const LAYERS: &[Layer] = &[Layer {
    key: "outline",
    title: "Outline",
    controls: OUTLINE,
    build: outline,
}];

const OUTLINE: &[Control] = &[
    Control::color("color", "Colour", [0.04, 0.035, 0.05]).primary(),
    Control::number("thickness", "Thickness (mm)", 1.5)
        .soft(0.0, 8.0)
        .primary(),
];

const METRES_PER_MILLIMETRE: f32 = 0.001;

fn outline(b: &mut Builder<'_>, c: &Wires, input: Bundle) -> Bundle {
    let width = b.multiply(c.get("thickness"), METRES_PER_MILLIMETRE);
    Bundle {
        outline: kit::emission(b, c.get("color")),
        outline_width: width,
        ..input
    }
}
