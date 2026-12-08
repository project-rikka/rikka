use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};

use rikka_shader_graph::{Builder, Input, Op, Wire};

use super::{Bundle, Control, Layer, Wires};
use crate::styles::{kit, looks};

pub(super) const LAYERS: &[Layer] = &[
    Layer {
        key: "color",
        title: "Colour adjust",
        controls: COLOR,
        build: color,
    },
    Layer {
        key: "posterize",
        title: "Posterize",
        controls: POSTERIZE,
        build: posterize,
    },
    Layer {
        key: "hatching",
        title: "Hatching",
        controls: HATCHING,
        build: hatching,
    },
    Layer {
        key: "halftone",
        title: "Halftone",
        controls: HALFTONE,
        build: halftone,
    },
];

const COLOR: &[Control] = &[
    Control::unit("hue", "Hue", 0.5).primary(),
    Control::number("saturation", "Saturation", 1.0)
        .soft(0.0, 2.0)
        .primary(),
    Control::number("brightness", "Brightness", 0.0)
        .soft(-1.0, 1.0)
        .primary(),
    Control::number("contrast", "Contrast", 0.0).soft(-1.0, 1.0),
    Control::color("tint", "Tint", [1.0, 1.0, 1.0]),
];

const POSTERIZE: &[Control] = &[
    Control::number("levels", "Steps", 4.0)
        .soft(2.0, 12.0)
        .primary(),
    Control::unit("strength", "Strength", 1.0).primary(),
];

const HATCHING: &[Control] = &[
    Control::color("ink", "Ink", [0.05, 0.05, 0.08]).primary(),
    Control::number("spacing", "Spacing (pixels)", 8.0)
        .soft(3.0, 32.0)
        .primary(),
    Control::unit("threshold", "Shadow threshold", 0.5).primary(),
    Control::angle("angle", "Angle", FRAC_PI_4),
    Control::unit("strength", "Strength", 1.0),
];

const HALFTONE: &[Control] = &[
    Control::color("ink", "Ink", [0.06, 0.06, 0.1]).primary(),
    Control::number("size", "Dot size (pixels)", 6.0)
        .soft(2.0, 32.0)
        .primary(),
    Control::unit("threshold", "Shadow threshold", 0.45).primary(),
    Control::angle("angle", "Angle", FRAC_PI_4),
    Control::unit("strength", "Strength", 1.0),
];

const LINE_FILL: f32 = 0.9;

fn tone(b: &mut Builder<'_>, seen: &Wire) -> Wire {
    let luminance = b.op(Op::Luminance, [seen.into()]);
    b.saturate(luminance)
}

fn shortfall(b: &mut Builder<'_>, tone: &Wire, threshold: &Wire) -> Wire {
    let floor = kit::maximum(b, threshold, 1e-3);
    let missing = b.subtract(threshold, tone);
    let share = kit::divide(b, missing, floor);
    b.saturate(share)
}

fn color(b: &mut Builder<'_>, c: &Wires, input: Bundle) -> Bundle {
    let seen = kit::shader_color(b, &input.surface);
    let turned = b.op(
        Op::HueSaturation,
        [
            seen.into(),
            c.get("hue").into(),
            c.get("saturation").into(),
            1.0.into(),
            1.0.into(),
        ],
    );
    let graded = b.op(
        Op::BrightnessContrast,
        [
            turned.into(),
            c.get("brightness").into(),
            c.get("contrast").into(),
        ],
    );
    let tinted = b.multiply(graded, c.get("tint"));
    input.repaint(b, tinted)
}

fn posterize(b: &mut Builder<'_>, c: &Wires, input: Bundle) -> Bundle {
    let seen = kit::shader_color(b, &input.surface);
    let levels = b.op(Op::Round, [c.get("levels").into()]);
    let levels = kit::maximum(b, levels, 1.0);
    let scaled = b.multiply(&seen, &levels);
    let stepped = b.op(Op::Round, [scaled.into()]);
    let stepped = kit::divide(b, stepped, levels);
    let color = b.lerp(seen, stepped, c.get("strength"));
    input.repaint(b, color)
}

fn hatching(b: &mut Builder<'_>, c: &Wires, input: Bundle) -> Bundle {
    looks::define_hatch(b);
    let seen = kit::shader_color(b, &input.surface);
    let tone = tone(b, &seen);
    let threshold = c.get("threshold");
    let light = shortfall(b, &tone, threshold);
    let light = b.multiply(light, LINE_FILL);
    let deep_threshold = b.multiply(threshold, 0.5);
    let deep = shortfall(b, &tone, &deep_threshold);
    let deep = b.multiply(deep, LINE_FILL);
    let screen = b.input(Input::ScreenPosition);
    let coord = kit::divide(b, screen, c.get("spacing"));
    let angle = c.get("angle");
    let crossing = b.add(angle, FRAC_PI_2);
    let first = looks::hatch_lines(
        b,
        [
            ("coord", (&coord).into()),
            ("angle", angle.into()),
            ("width", light.into()),
        ],
    );
    let second = looks::hatch_lines(
        b,
        [
            ("coord", coord.into()),
            ("angle", crossing.into()),
            ("width", deep.into()),
        ],
    );
    let ink = kit::maximum(b, first, second);
    let ink = b.multiply(ink, c.get("strength"));
    let color = b.lerp(seen, c.get("ink"), ink);
    input.repaint(b, color)
}

fn halftone(b: &mut Builder<'_>, c: &Wires, input: Bundle) -> Bundle {
    looks::define_halftone(b);
    let seen = kit::shader_color(b, &input.surface);
    let tone = tone(b, &seen);
    let density = shortfall(b, &tone, c.get("threshold"));
    let screen = b.input(Input::ScreenPosition);
    let dots = looks::halftone_dots(
        b,
        [
            ("screen", screen.into()),
            ("size", c.get("size").into()),
            ("angle", c.get("angle").into()),
            ("density", density.into()),
        ],
    );
    let ink = b.multiply(dots, c.get("strength"));
    let color = b.lerp(seen, c.get("ink"), ink);
    input.repaint(b, color)
}
