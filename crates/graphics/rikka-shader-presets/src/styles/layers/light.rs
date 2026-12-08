use std::f32::consts::PI;

use rikka_shader_graph::{Builder, Wire};

use super::{Bundle, Control, Layer, Wires, fresnel};
use crate::styles::{blocks, kit};

pub(super) const LAYERS: &[Layer] = &[
    Layer {
        key: "rim_light",
        title: "Rim light",
        controls: RIM_LIGHT,
        build: rim_light,
    },
    Layer {
        key: "screen_rim",
        title: "Screen rim",
        controls: SCREEN_RIM,
        build: screen_rim,
    },
    Layer {
        key: "highlight",
        title: "Highlight",
        controls: HIGHLIGHT,
        build: highlight,
    },
    Layer {
        key: "wet",
        title: "Wet look",
        controls: WET,
        build: wet,
    },
];

const RIM_LIGHT: &[Control] = &[
    Control::color("color", "Colour", [1.0, 0.92, 0.85]).primary(),
    Control::number("strength", "Strength", 1.0)
        .soft(0.0, 4.0)
        .primary(),
    Control::unit("width", "Width", 0.4).primary(),
    Control::unit("follow", "Follow the light", 0.7),
];

const SCREEN_RIM: &[Control] = &[
    Control::color("color", "Colour", [1.0, 1.0, 1.0]).primary(),
    Control::number("strength", "Strength", 1.0)
        .soft(0.0, 4.0)
        .primary(),
    Control::number("width", "Width (pixels)", 3.0)
        .soft(0.0, 12.0)
        .primary(),
];

const HIGHLIGHT: &[Control] = &[
    Control::color("color", "Colour", [1.0, 1.0, 1.0]).primary(),
    Control::number("strength", "Strength", 1.0)
        .soft(0.0, 4.0)
        .primary(),
    Control::unit("size", "Size", 0.3).primary(),
    Control::number("softness", "Softness", 0.05).soft(0.0, 0.5),
];

const WET: &[Control] = &[
    Control::unit("wetness", "Wetness", 0.6).primary(),
    Control::unit("darken", "Darkening", 0.4).primary(),
    Control::unit("gloss", "Gloss", 0.8).primary(),
];

fn rim_light(b: &mut Builder<'_>, c: &Wires, input: Bundle) -> Bundle {
    blocks::define_light_rim(b);
    let normal = kit::normal(b);
    let power = b.lerp(12.0, 1.5, c.get("width"));
    let rim = fresnel(b, power);
    let follow = c.get("follow");
    let lit_share = b.multiply(&rim, follow);
    let lit = blocks::light_rim(
        b,
        [
            ("rim", lit_share.into()),
            ("normal", normal.into()),
            ("color", c.get("color").into()),
            ("strength", c.get("strength").into()),
        ],
    );
    let unlit_share = kit::one_minus(b, follow);
    let glow = b.multiply(rim, unlit_share);
    let glow = b.multiply(glow, c.get("strength"));
    let glow = b.multiply(c.get("color"), glow);
    input.light_over(b, &lit).emit_over(b, glow)
}

fn screen_rim(b: &mut Builder<'_>, c: &Wires, input: Bundle) -> Bundle {
    blocks::define_light_rim(b);
    let normal = kit::normal(b);
    let found = blocks::depth_rim(b, &normal, c.get("width"));
    let lit = blocks::light_rim(
        b,
        [
            ("rim", found.into()),
            ("normal", normal.into()),
            ("color", c.get("color").into()),
            ("strength", c.get("strength").into()),
        ],
    );
    input.light_over(b, &lit)
}

fn specular(
    b: &mut Builder<'_>,
    shininess: Wire,
    softness: impl Into<rikka_shader_graph::Arg>,
) -> Wire {
    let shine = kit::value(
        b,
        "npr.stepped_specular",
        "value",
        [
            ("shininess", shininess.into()),
            ("softness", softness.into()),
        ],
    );
    let normal = kit::normal(b);
    let light = kit::node(b, "light.sample", [("normal", normal.into())]);
    let radiance = b.out(light, "color");
    let falloff = b.out(light, "attenuation");
    let visible = kit::value(b, "light.shadow", "visibility", []);
    let lit = b.multiply(shine, radiance);
    let lit = b.multiply(lit, falloff);
    let lit = b.multiply(lit, visible);
    b.multiply(lit, 1.0 / PI)
}

fn highlight(b: &mut Builder<'_>, c: &Wires, input: Bundle) -> Bundle {
    let shininess = b.lerp(400.0, 12.0, c.get("size"));
    let shine = specular(b, shininess, c.get("softness"));
    let tint = b.multiply(c.get("color"), c.get("strength"));
    let lit = b.multiply(shine, tint);
    input.light_over(b, &lit)
}

fn wet(b: &mut Builder<'_>, c: &Wires, input: Bundle) -> Bundle {
    let wetness = c.get("wetness");
    let seen = kit::shader_color(b, &input.surface);
    let loss = b.multiply(c.get("darken"), wetness);
    let kept = kit::one_minus(b, loss);
    let soaked = b.multiply(seen, kept);
    let shininess = b.lerp(80.0, 900.0, c.get("gloss"));
    let shine = specular(b, shininess, 0.02);
    let shine = b.multiply(shine, wetness);
    let shine = b.multiply(shine, 4.0);
    input.repaint(b, soaked).light_over(b, &shine)
}
