use std::f32::consts::TAU;

use rikka_shader_graph::{Builder, Input, Op, Wire};
use rikka_slang::TextureKind;

use super::{Bundle, Control, Layer, Wires, fresnel};
use crate::styles::kit;

pub(super) const LAYERS: &[Layer] = &[
    Layer {
        key: "glow",
        title: "Glow",
        controls: GLOW,
        build: glow,
    },
    Layer {
        key: "iridescence",
        title: "Iridescence",
        controls: IRIDESCENCE,
        build: iridescence,
    },
    Layer {
        key: "matcap",
        title: "Matcap",
        controls: MATCAP,
        build: matcap,
    },
    Layer {
        key: "dissolve",
        title: "Dissolve",
        controls: DISSOLVE,
        build: dissolve,
    },
    Layer {
        key: "hologram",
        title: "Hologram",
        controls: HOLOGRAM,
        build: hologram,
    },
    Layer {
        key: "grime",
        title: "Grime",
        controls: GRIME,
        build: grime,
    },
    Layer {
        key: "gradient",
        title: "Height gradient",
        controls: GRADIENT,
        build: gradient,
    },
];

const MATCAP_MODES: &[&str] = &["add", "multiply", "mix", "overlay", "screen"];

const GLOW: &[Control] = &[
    Control::color("color", "Colour", [1.0, 0.55, 0.25]).primary(),
    Control::number("strength", "Strength", 2.0)
        .soft(0.0, 16.0)
        .primary(),
    Control::number("pulse_speed", "Pulses per second", 0.0)
        .soft(0.0, 4.0)
        .primary(),
    Control::unit("pulse_depth", "Pulse depth", 0.5),
    Control::unit("edges", "Edges only", 0.0),
];

const IRIDESCENCE: &[Control] = &[
    Control::number("strength", "Strength", 0.6)
        .soft(0.0, 2.0)
        .primary(),
    Control::number("bands", "Bands", 1.5)
        .soft(0.5, 6.0)
        .primary(),
    Control::unit("shift", "Hue shift", 0.0).primary(),
    Control::number("speed", "Drift", 0.0).soft(0.0, 2.0),
];

const MATCAP: &[Control] = &[
    Control::texture("texture", "Picture", TextureKind::Colour).primary(),
    Control::number("strength", "Strength", 1.0)
        .soft(0.0, 2.0)
        .primary(),
    Control::options("mode", "Blend", MATCAP_MODES, 0).primary(),
    Control::color("tint", "Tint", [1.0, 1.0, 1.0]),
];

const DISSOLVE: &[Control] = &[
    Control::unit("amount", "Amount", 0.35).primary(),
    Control::number("scale", "Patch size", 10.0)
        .soft(1.0, 40.0)
        .primary(),
    Control::color("edge_color", "Edge colour", [1.0, 0.35, 0.08]).primary(),
    Control::number("edge_glow", "Edge glow", 4.0).soft(0.0, 16.0),
    Control::number("edge", "Edge width", 0.04).soft(0.0, 0.2),
];

const HOLOGRAM: &[Control] = &[
    Control::color("color", "Colour", [0.25, 0.85, 1.0]).primary(),
    Control::number("strength", "Strength", 1.5)
        .soft(0.0, 4.0)
        .primary(),
    Control::number("lines", "Lines per metre", 60.0)
        .soft(5.0, 200.0)
        .primary(),
    Control::unit("gap", "Gap", 0.35),
    Control::number("speed", "Scroll", 0.5).soft(0.0, 2.0),
    Control::unit("blend", "Coverage", 0.85),
];

const GRIME: &[Control] = &[
    Control::color("color", "Colour", [0.45, 0.33, 0.22]).primary(),
    Control::unit("amount", "Amount", 0.4).primary(),
    Control::number("scale", "Patch size", 14.0)
        .soft(1.0, 60.0)
        .primary(),
];

const GRADIENT: &[Control] = &[
    Control::color("top", "Top", [1.0, 0.85, 0.95]).primary(),
    Control::color("bottom", "Bottom", [0.75, 0.8, 1.0]).primary(),
    Control::unit("amount", "Amount", 0.5).primary(),
    Control::number("low", "Bottom height (m)", 0.0).soft(-1.0, 3.0),
    Control::number("high", "Top height (m)", 1.7).soft(-1.0, 3.0),
];

fn glow(b: &mut Builder<'_>, c: &Wires, input: Bundle) -> Bundle {
    let time = b.input(Input::Time);
    let cycles = b.multiply(time, c.get("pulse_speed"));
    let phase = b.multiply(cycles, TAU);
    let swing = b.op(Op::Cosine, [phase.into()]);
    let swing = kit::one_minus(b, swing);
    let swing = b.multiply(swing, 0.5);
    let dip = b.multiply(swing, c.get("pulse_depth"));
    let pulse = kit::one_minus(b, dip);
    let rim = fresnel(b, 3.0);
    let mask = b.lerp(1.0, rim, c.get("edges"));
    let light = b.multiply(c.get("color"), c.get("strength"));
    let light = b.multiply(light, pulse);
    let light = b.multiply(light, mask);
    input.emit_over(b, light)
}

fn iridescence(b: &mut Builder<'_>, c: &Wires, input: Bundle) -> Bundle {
    let normal = kit::normal(b);
    let view = kit::view(b);
    let facing = b.dot(normal, view);
    let banded = b.multiply(facing, c.get("bands"));
    let time = b.input(Input::Time);
    let drift = b.multiply(time, c.get("speed"));
    let hue = b.add(banded, c.get("shift"));
    let hue = b.add(hue, drift);
    let hue = b.op(Op::Fraction, [hue.into()]);
    let hsv = kit::combine(b, [hue.into(), 0.65.into(), 1.0.into()]);
    let color = b.op(Op::HsvToRgb, [hsv.into()]);
    let rim = fresnel(b, 2.0);
    let light = b.multiply(color, rim);
    let light = b.multiply(light, c.get("strength"));
    input.emit_over(b, light)
}

fn matcap(b: &mut Builder<'_>, c: &Wires, input: Bundle) -> Bundle {
    let seen = kit::shader_color(b, &input.surface);
    let normal = kit::normal(b);
    let view = kit::view(b);
    let uv = kit::value(
        b,
        "npr.matcap_uv",
        "uv",
        [("normal", normal.into()), ("view", view.into())],
    );
    let texture = c.get("texture");
    let bound = kit::value(b, "texture.bound", "value", [("texture", texture.into())]);
    let blended = kit::value(
        b,
        "npr.matcap",
        "color",
        [
            ("base", seen.into()),
            ("texture", texture.into()),
            ("uv", uv.into()),
            ("tint", c.get("tint").into()),
            ("mask", bound.into()),
            ("strength", c.get("strength").into()),
            ("mode", c.get("mode").into()),
        ],
    );
    input.repaint(b, blended)
}

fn noise(b: &mut Builder<'_>, scale: &Wire) -> Wire {
    let at = kit::uv(b);
    b.op(Op::GradientNoise, [at.into(), scale.into()])
}

fn dissolve(b: &mut Builder<'_>, c: &Wires, input: Bundle) -> Bundle {
    let amount = c.get("amount");
    let pattern = noise(b, c.get("scale"));
    let kept = b.op(Op::Step, [amount.into(), (&pattern).into()]);
    let alpha = b.multiply(&input.alpha, &kept);
    let edge_end = b.add(amount, c.get("edge"));
    let fading = b.smoothstep(amount, edge_end, &pattern);
    let band = kit::one_minus(b, fading);
    let band = b.multiply(band, &kept);
    let present = b.multiply(amount, 50.0);
    let present = b.saturate(present);
    let band = b.multiply(band, present);
    let light = b.multiply(c.get("edge_color"), c.get("edge_glow"));
    let light = b.multiply(light, band);
    let glowing = input.emit_over(b, light);
    Bundle { alpha, ..glowing }
}

fn hologram(b: &mut Builder<'_>, c: &Wires, input: Bundle) -> Bundle {
    let at = kit::position(b);
    let height = kit::channel(b, &at, "y");
    let across = b.multiply(height, c.get("lines"));
    let time = b.input(Input::Time);
    let scroll = b.multiply(time, c.get("speed"));
    let across = b.add(across, scroll);
    let inside = b.op(Op::Fraction, [across.into()]);
    let line = b.op(Op::Step, [c.get("gap").into(), inside.into()]);
    let coverage = c.get("blend");
    let cut = kit::one_minus(b, &line);
    let cut = b.multiply(cut, coverage);
    let kept = kit::one_minus(b, cut);
    let alpha = b.multiply(&input.alpha, kept);
    let rim = fresnel(b, 2.0);
    let shine = b.add(rim, 0.3);
    let light = b.multiply(c.get("color"), c.get("strength"));
    let light = b.multiply(light, shine);
    let glow = kit::emission(b, light);
    let surface = kit::mix_shader(b, &input.surface, &glow, coverage);
    Bundle {
        surface,
        alpha,
        ..input
    }
}

fn grime(b: &mut Builder<'_>, c: &Wires, input: Bundle) -> Bundle {
    let scale = c.get("scale");
    let coarse = noise(b, scale);
    let fine_scale = b.multiply(scale, 2.3);
    let fine = noise(b, &fine_scale);
    let fine = b.multiply(fine, 0.5);
    let pattern = b.add(coarse, fine);
    let pattern = b.multiply(pattern, 1.0 / 1.5);
    let low = kit::one_minus(b, c.get("amount"));
    let high = b.add(&low, 0.15);
    let mask = b.smoothstep(low, high, pattern);
    let seen = kit::shader_color(b, &input.surface);
    let stained = b.multiply(&seen, c.get("color"));
    let color = b.lerp(seen, stained, mask);
    input.repaint(b, color)
}

fn gradient(b: &mut Builder<'_>, c: &Wires, input: Bundle) -> Bundle {
    let at = kit::position(b);
    let height = kit::channel(b, &at, "y");
    let along = b.smoothstep(c.get("low"), c.get("high"), height);
    let tint = b.lerp(c.get("bottom"), c.get("top"), along);
    let seen = kit::shader_color(b, &input.surface);
    let tinted = b.multiply(&seen, tint);
    let color = b.lerp(seen, tinted, c.get("amount"));
    input.repaint(b, color)
}
