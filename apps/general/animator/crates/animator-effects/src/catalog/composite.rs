use rikka_shader_graph::{
    Arg, Behavior, BlendMode, Builder, Input, Library, NodeKind, Op, PortType, Wire,
};
use rikka_shader_presets::layers::{Control, Wires};

use crate::recipe::{Build, Composed, Family, Recipe, Section};

const EFFECT_PREFIX: &str = "effect.";
const FILTER_PREFIX: &str = "filter.";
const TONEMAP: &str = "filter.tonemap";
const LENS: &str = "filter.lens";

fn family(id: &str) -> Family {
    match id {
        "glow" | "emission_bloom" | "fog_glow" | "halation" | "lens_flare" | "streaks"
        | "lens_dirt" | "layer_bloom" | "layer_glow" => Family::Light,
        "exposure" | "grade" | "tonemap" | "white_balance" | "cdl" | "channel_mixer" | "hsl"
        | "split_toning" | "color_lookup" | "color_key" | "layer_tint" => Family::Color,
        "depth_of_field" | "motion_blur" | "gaussian_blur" | "bokeh_blur" | "radial_blur"
        | "directional_blur" | "bilateral" => Family::Blur,
        "lens"
        | "vignette"
        | "chromatic_aberration"
        | "lens_distortion"
        | "panini"
        | "anamorphic"
        | "heat_distortion" => Family::Lens,
        "film_grain" | "gate_weave" | "letterbox" | "frame_overlay" => Family::Film,
        "sharpen" | "unsharp_mask" | "median" | "dilate_erode" | "edge_detect" => Family::Detail,
        "trails" | "frame_blend" | "datamosh" => Family::Motion,
        _ => Family::Stylize,
    }
}

fn primary(id: &str) -> Option<&'static [&'static str]> {
    Some(match id {
        "glow" => &["bloom", "radius", "threshold", "tint"],
        "exposure" => &["metering", "compensation"],
        "grade" => &["contrast", "saturation", "temperature", "vibrance"],
        "tonemap" => &["tone", "look", "preserve_hue"],
        "lens" => &["vignette", "chromatic_aberration", "grain", "sharpen"],
        "depth_of_field" => &["focus", "aperture"],
        "emission_bloom" | "layer_bloom" => &["intensity", "radius", "tint"],
        "lens_flare" => &["amount", "threshold", "tint"],
        "streaks" => &["amount", "count", "length"],
        "lens_dirt" => &["dirt", "intensity", "tint"],
        "layer_glow" => &["color", "radius", "intensity"],
        "hsl" => &["saturation.orange", "saturation.blue", "saturation.green"],
        "split_toning" => &["shadows", "highlights", "balance", "amount"],
        "color_lookup" => &["table", "amount"],
        "layer_tint" => &["color", "amount"],
        "radial_blur" => &["mode", "amount", "center"],
        "bokeh_blur" => &["radius", "blades", "curvature"],
        "vignette" => &["strength", "radius", "softness", "color"],
        "lens_distortion" => &["amount", "dispersion"],
        "film_grain" => &["amount", "size", "color"],
        "gate_weave" => &["weave", "flicker"],
        "letterbox" => &["aspect", "color", "softness"],
        "frame_overlay" => &["picture", "fit", "opacity"],
        "halftone" => &["pattern", "cell", "ink", "paper"],
        "screentone" => &["pattern", "cell", "ink"],
        "sketch" => &["strokes.spacing", "darkness", "pencil", "paper"],
        "crt" => &["curvature", "scanlines", "glow"],
        "speed_lines" => &["density", "thickness", "color"],
        "outline" => &["width", "color", "opacity"],
        "edge_detect" => &["kernel", "gain", "amount"],
        "heat_distortion" => &["strength", "scale", "speed"],
        "datamosh" => &["amount", "block"],
        _ => return None,
    })
}

fn section(id: &str) -> Section {
    if id == TONEMAP {
        return Section::Tone;
    }
    if id == LENS {
        return Section::Display;
    }
    match rikka_shader_compile::builtin_of(id) {
        Some(effect) if effect.is_display_referred() => Section::Display,
        _ => Section::Scene,
    }
}

fn filters(library: &Library) -> Vec<Recipe> {
    library
        .specs()
        .filter(|spec| matches!(spec.behavior, Behavior::Filter))
        .filter_map(|spec| {
            let short = spec
                .id
                .strip_prefix(EFFECT_PREFIX)
                .or_else(|| spec.id.strip_prefix(FILTER_PREFIX))?;
            let ports = spec
                .inputs
                .iter()
                .skip(1)
                .filter(|port| matches!(port.ty, PortType::Value(ty) if ty.is_number()));
            let primary = match primary(short) {
                Some(named) => named.to_vec(),
                None => ports.take(3).map(|port| port.name).collect(),
            };
            Some(Recipe {
                id: short,
                title: spec.title,
                family: family(short),
                section: section(spec.id),
                primary,
                build: Build::Filter(spec.id),
            })
        })
        .collect()
}

fn composed(
    id: &'static str,
    title: &'static str,
    family: Family,
    section: Section,
    controls: &'static [Control],
    build: fn(&mut Builder<'_>, &Wires, Wire) -> Wire,
) -> Recipe {
    Recipe {
        id,
        title,
        family,
        section,
        primary: controls
            .iter()
            .filter(|control| control.primary)
            .map(|control| control.name)
            .collect(),
        build: Build::Composed(Composed { controls, build }),
    }
}

pub(super) fn recipes(library: &Library) -> Vec<Recipe> {
    let mut recipes = filters(library);
    recipes.extend([
        composed(
            "soft_focus",
            "Soft focus",
            Family::Light,
            Section::Scene,
            SOFT_FOCUS,
            soft_focus,
        ),
        composed(
            "god_rays",
            "God rays",
            Family::Light,
            Section::Scene,
            GOD_RAYS,
            god_rays,
        ),
        composed(
            "light_leak",
            "Light leak",
            Family::Light,
            Section::Display,
            LIGHT_LEAK,
            light_leak,
        ),
        composed(
            "adjust",
            "Adjust",
            Family::Color,
            Section::Display,
            ADJUST,
            adjust,
        ),
        composed(
            "gradient_map",
            "Gradient map",
            Family::Color,
            Section::Display,
            GRADIENT_MAP,
            gradient_map,
        ),
        composed(
            "monochrome",
            "Monochrome",
            Family::Color,
            Section::Display,
            MONOCHROME,
            monochrome,
        ),
        composed(
            "bleach_bypass",
            "Bleach bypass",
            Family::Color,
            Section::Display,
            BLEACH_BYPASS,
            bleach_bypass,
        ),
        composed(
            "invert",
            "Invert",
            Family::Color,
            Section::Display,
            INVERT,
            invert,
        ),
        composed(
            "gradient_overlay",
            "Gradient overlay",
            Family::Color,
            Section::Display,
            GRADIENT_OVERLAY,
            gradient_overlay,
        ),
        composed(
            "tilt_shift",
            "Tilt shift",
            Family::Blur,
            Section::Scene,
            TILT_SHIFT,
            tilt_shift,
        ),
        composed(
            "rgb_split",
            "RGB split",
            Family::Lens,
            Section::Display,
            RGB_SPLIT,
            rgb_split,
        ),
        composed(
            "old_film",
            "Old film",
            Family::Film,
            Section::Display,
            OLD_FILM,
            old_film,
        ),
        composed(
            "night_vision",
            "Night vision",
            Family::Film,
            Section::Display,
            NIGHT_VISION,
            night_vision,
        ),
        composed(
            "paper",
            "Paper",
            Family::Stylize,
            Section::Display,
            PAPER,
            paper,
        ),
        composed(
            "watercolor",
            "Watercolor",
            Family::Stylize,
            Section::Display,
            WATERCOLOR,
            watercolor,
        ),
    ]);
    recipes
}

const SOFT_FOCUS: &[Control] = &[
    Control::number("radius", "Radius", 18.0)
        .soft(2.0, 80.0)
        .primary(),
    Control::unit("amount", "Amount", 0.5).primary(),
    Control::unit("glow", "Glow", 0.25).primary(),
];

const GOD_RAYS: &[Control] = &[
    Control::number("amount", "Amount", 1.0)
        .soft(0.0, 4.0)
        .primary(),
    Control::unit("length", "Length", 0.5).primary(),
    Control::plane("center", "Centre", [0.5, 0.3]).primary(),
    Control::number("threshold", "Threshold", 1.0).soft(0.0, 8.0),
    Control::color("tint", "Tint", [1.0, 0.92, 0.78]),
];

const LIGHT_LEAK: &[Control] = &[
    Control::color("color", "Colour", [1.0, 0.45, 0.15]).primary(),
    Control::unit("amount", "Amount", 0.5).primary(),
    Control::number("drift", "Drift", 0.2)
        .soft(0.0, 1.0)
        .primary(),
    Control::unit("size", "Size", 0.5),
    Control::angle("angle", "Angle", 0.6),
];

const ADJUST: &[Control] = &[
    Control::number("brightness", "Brightness", 0.0)
        .soft(-1.0, 1.0)
        .primary(),
    Control::number("contrast", "Contrast", 0.0)
        .soft(-1.0, 1.0)
        .primary(),
    Control::number("saturation", "Saturation", 1.0)
        .soft(0.0, 2.0)
        .primary(),
    Control::unit("hue", "Hue", 0.5),
];

const GRADIENT_MAP: &[Control] = &[
    Control::color("shadows", "Shadows", [0.1, 0.05, 0.25]).primary(),
    Control::color("midtones", "Midtones", [0.8, 0.35, 0.4]).primary(),
    Control::color("highlights", "Highlights", [1.0, 0.92, 0.7]).primary(),
    Control::unit("amount", "Amount", 0.6).primary(),
];

const MONOCHROME: &[Control] = &[
    Control::color("tint", "Tint", [1.0, 1.0, 1.0]).primary(),
    Control::unit("amount", "Amount", 1.0).primary(),
    Control::number("contrast", "Contrast", 0.0)
        .soft(-1.0, 1.0)
        .primary(),
];

const BLEACH_BYPASS: &[Control] = &[Control::unit("amount", "Amount", 0.6).primary()];

const INVERT: &[Control] = &[Control::unit("amount", "Amount", 1.0).primary()];

const BLENDS: &[&str] = &["soft_light", "overlay", "multiply", "screen", "color"];

const GRADIENT_OVERLAY: &[Control] = &[
    Control::color("top", "Top", [1.0, 0.75, 0.55]).primary(),
    Control::color("bottom", "Bottom", [0.35, 0.4, 0.9]).primary(),
    Control::unit("amount", "Amount", 0.4).primary(),
    Control::options("blend", "Blend", BLENDS, 0),
    Control::angle("angle", "Angle", 0.0),
];

const TILT_SHIFT: &[Control] = &[
    Control::unit("focus", "Focus height", 0.55).primary(),
    Control::unit("band", "Sharp band", 0.2).primary(),
    Control::number("blur", "Blur", 18.0)
        .soft(0.0, 80.0)
        .primary(),
];

const RGB_SPLIT: &[Control] = &[
    Control::number("amount", "Shift (pixels)", 6.0)
        .soft(0.0, 40.0)
        .primary(),
    Control::unit("jitter", "Glitch", 0.0).primary(),
    Control::angle("angle", "Angle", 0.0),
    Control::number("speed", "Glitch speed", 8.0).soft(0.0, 30.0),
];

const OLD_FILM: &[Control] = &[
    Control::unit("age", "Age", 0.6).primary(),
    Control::unit("grain", "Grain", 0.5).primary(),
    Control::unit("flicker", "Flicker", 0.4).primary(),
    Control::unit("vignette", "Vignette", 0.5),
];

const NIGHT_VISION: &[Control] = &[
    Control::color("tint", "Tint", [0.35, 1.0, 0.4]).primary(),
    Control::number("gain", "Gain", 1.5)
        .soft(0.0, 4.0)
        .primary(),
    Control::unit("noise", "Noise", 0.4).primary(),
];

const PAPER: &[Control] = &[
    Control::color("color", "Paper colour", [0.97, 0.94, 0.86]).primary(),
    Control::unit("amount", "Amount", 0.5).primary(),
    Control::number("grain", "Grain", 6.0)
        .soft(1.0, 20.0)
        .primary(),
];

const WATERCOLOR: &[Control] = &[
    Control::number("radius", "Brush size", 6.0)
        .soft(1.0, 16.0)
        .primary(),
    Control::unit("bleed", "Pigment", 0.5).primary(),
    Control::unit("paper", "Paper", 0.4).primary(),
];

fn filter<const N: usize>(b: &mut Builder<'_>, id: &str, inputs: [(&str, Arg); N]) -> Wire {
    let node = b.external(id, inputs);
    b.out(node, "image")
}

fn rgb(b: &mut Builder<'_>, image: &Wire) -> Wire {
    b.swizzle(image, "xyz")
}

fn repaint(b: &mut Builder<'_>, image: &Wire, color: Wire) -> Wire {
    let alpha = b.swizzle(image, "w");
    let [r, g, blue] = ["x", "y", "z"].map(|channel| b.swizzle(&color, channel));
    let node = b.with(
        NodeKind::Op(Op::Combine),
        [
            ("x", r.into()),
            ("y", g.into()),
            ("z", blue.into()),
            ("w", alpha.into()),
        ],
    );
    b.out(node, "xyzw")
}

fn luminance(b: &mut Builder<'_>, color: &Wire) -> Wire {
    b.op(Op::Luminance, [color.into()])
}

fn uv(b: &mut Builder<'_>) -> Wire {
    b.input(Input::Uv)
}

fn paper_grain(b: &mut Builder<'_>, scale: impl Into<Arg>) -> Wire {
    let at = uv(b);
    let size = b.input(Input::Size);
    let aspect = {
        let width = b.swizzle(&size, "x");
        let height = b.swizzle(&size, "y");
        b.op(Op::Divide, [width.into(), height.into()])
    };
    let squared = {
        let across = b.swizzle(&at, "x");
        let across = b.multiply(across, aspect);
        let down = b.swizzle(&at, "y");
        let node = b.with(
            NodeKind::Op(Op::Combine),
            [("x", across.into()), ("y", down.into())],
        );
        b.out(node, "xy")
    };
    let scale = b.multiply(scale, 60.0);
    let fibre = b.op(Op::GradientNoise, [(&squared).into(), (&scale).into()]);
    let fine_scale = b.multiply(&scale, 7.0);
    let fine = b.op(Op::ValueNoise, [squared.into(), fine_scale.into()]);
    let fibre = b.multiply(fibre, 0.7);
    let fine = b.multiply(fine, 0.3);
    let texture = b.add(fibre, fine);
    let texture = b.multiply(texture, 0.15);
    b.add(texture, 0.85)
}

fn soft_focus(b: &mut Builder<'_>, c: &Wires, image: Wire) -> Wire {
    let blurred = filter(
        b,
        "effect.gaussian_blur",
        [
            ("image", (&image).into()),
            ("radius", c.get("radius").into()),
        ],
    );
    let lighter = b.op(Op::Maximum, [(&image).into(), (&blurred).into()]);
    let soft = b.lerp(&image, lighter, c.get("amount"));
    let glow = b.multiply(c.get("glow"), 0.5);
    let glow = b.multiply(blurred, glow);
    b.add(soft, glow)
}

fn god_rays(b: &mut Builder<'_>, c: &Wires, image: Wire) -> Wire {
    let color = rgb(b, &image);
    let bright = luminance(b, &color);
    let floor = b.op(Op::Maximum, [(&bright).into(), 1e-4.into()]);
    let over = b.subtract(&bright, c.get("threshold"));
    let over = b.op(Op::Maximum, [over.into(), 0.0.into()]);
    let share = b.op(Op::Divide, [over.into(), floor.into()]);
    let source = b.multiply(color, share);
    let source = repaint(b, &image, source);
    let rays = filter(
        b,
        "effect.radial_blur",
        [
            ("image", source.into()),
            ("center", c.get("center").into()),
            ("amount", c.get("length").into()),
        ],
    );
    let rays = rgb(b, &rays);
    let rays = b.multiply(rays, c.get("tint"));
    let rays = b.multiply(rays, c.get("amount"));
    let color = rgb(b, &image);
    let lit = b.add(color, rays);
    repaint(b, &image, lit)
}

fn light_leak(b: &mut Builder<'_>, c: &Wires, image: Wire) -> Wire {
    let time = b.input(Input::Time);
    let sway = b.multiply(time, c.get("drift"));
    let sway = b.op(Op::Sine, [sway.into()]);
    let sway = b.multiply(sway, 0.5);
    let angle = b.add(c.get("angle"), sway);
    let across = b.op(Op::Cosine, [(&angle).into()]);
    let down = b.op(Op::Sine, [angle.into()]);
    let across = b.multiply(across, 0.7);
    let down = b.multiply(down, 0.7);
    let across = b.add(across, 0.5);
    let down = b.add(down, 0.5);
    let source = {
        let node = b.with(
            NodeKind::Op(Op::Combine),
            [("x", across.into()), ("y", down.into())],
        );
        b.out(node, "xy")
    };
    let at = uv(b);
    let distance = b.op(Op::Distance, [at.into(), source.into()]);
    let reach = b.add(c.get("size"), 0.3);
    let falloff = b.smoothstep(0.0, reach, distance);
    let falloff = b.op(Op::OneMinus, [falloff.into()]);
    let opacity = b.multiply(falloff, c.get("amount"));
    let color = rgb(b, &image);
    let leaked = b.blend(BlendMode::Screen, color, c.get("color"), opacity);
    repaint(b, &image, leaked)
}

fn adjust(b: &mut Builder<'_>, c: &Wires, image: Wire) -> Wire {
    let color = rgb(b, &image);
    let turned = b.op(
        Op::HueSaturation,
        [
            color.into(),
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
    repaint(b, &image, graded)
}

fn gradient_map(b: &mut Builder<'_>, c: &Wires, image: Wire) -> Wire {
    let color = rgb(b, &image);
    let tone = luminance(b, &color);
    let tone = b.saturate(tone);
    let lower = b.multiply(&tone, 2.0);
    let lower = b.saturate(lower);
    let upper = b.multiply(&tone, 2.0);
    let upper = b.subtract(upper, 1.0);
    let upper = b.saturate(upper);
    let dark = b.lerp(c.get("shadows"), c.get("midtones"), lower);
    let light = b.lerp(c.get("midtones"), c.get("highlights"), upper);
    let bright = b.op(Op::Step, [0.5.into(), tone.into()]);
    let node = b.with(
        NodeKind::Op(Op::Switch),
        [
            ("a", dark.into()),
            ("b", light.into()),
            ("condition", bright.into()),
        ],
    );
    let mapped = b.out(node, "value");
    let mixed = b.lerp(color, mapped, c.get("amount"));
    repaint(b, &image, mixed)
}

fn monochrome(b: &mut Builder<'_>, c: &Wires, image: Wire) -> Wire {
    let color = rgb(b, &image);
    let tone = luminance(b, &color);
    let grey = b.multiply(c.get("tint"), tone);
    let graded = b.op(
        Op::BrightnessContrast,
        [grey.into(), 0.0.into(), c.get("contrast").into()],
    );
    let mixed = b.lerp(color, graded, c.get("amount"));
    repaint(b, &image, mixed)
}

fn bleach_bypass(b: &mut Builder<'_>, c: &Wires, image: Wire) -> Wire {
    let color = rgb(b, &image);
    let tone = luminance(b, &color);
    let grey = b.multiply([1.0, 1.0, 1.0], tone);
    let overlaid = b.blend(BlendMode::Overlay, &color, grey, 1.0);
    let muted = b.op(Op::Saturation, [overlaid.into(), 0.6.into()]);
    let mixed = b.lerp(color, muted, c.get("amount"));
    repaint(b, &image, mixed)
}

fn invert(b: &mut Builder<'_>, c: &Wires, image: Wire) -> Wire {
    let color = rgb(b, &image);
    let inverted = b.op(Op::Invert, [color.into(), c.get("amount").into()]);
    repaint(b, &image, inverted)
}

fn gradient_overlay(b: &mut Builder<'_>, c: &Wires, image: Wire) -> Wire {
    let at = uv(b);
    let centred = b.subtract(at, [0.5, 0.5]);
    let angle = c.get("angle");
    let across = b.op(Op::Sine, [angle.into()]);
    let down = b.op(Op::Cosine, [angle.into()]);
    let down = b.op(Op::Negate, [down.into()]);
    let direction = {
        let node = b.with(
            NodeKind::Op(Op::Combine),
            [("x", across.into()), ("y", down.into())],
        );
        b.out(node, "xy")
    };
    let along = b.dot(centred, direction);
    let along = b.add(along, 0.5);
    let along = b.saturate(along);
    let gradient = b.lerp(c.get("bottom"), c.get("top"), along);
    let color = rgb(b, &image);
    let amount = c.get("amount");
    let modes = [
        BlendMode::SoftLight,
        BlendMode::Overlay,
        BlendMode::Multiply,
        BlendMode::Screen,
        BlendMode::Color,
    ];
    let blended: Vec<Wire> = modes
        .iter()
        .map(|mode| b.blend(*mode, &color, &gradient, amount))
        .collect();
    let chosen = c.get("blend");
    let mut picked = blended[0].clone();
    for (index, candidate) in blended.iter().enumerate().skip(1) {
        let edge = index as f32 - 0.5;
        let reached = b.op(Op::Step, [edge.into(), chosen.into()]);
        let node = b.with(
            NodeKind::Op(Op::Switch),
            [
                ("a", picked.into()),
                ("b", candidate.into()),
                ("condition", reached.into()),
            ],
        );
        picked = b.out(node, "value");
    }
    repaint(b, &image, picked)
}

fn tilt_shift(b: &mut Builder<'_>, c: &Wires, image: Wire) -> Wire {
    let at = uv(b);
    let height = b.swizzle(at, "y");
    let offset = b.subtract(height, c.get("focus"));
    let offset = b.op(Op::Absolute, [offset.into()]);
    let half = b.multiply(c.get("band"), 0.5);
    let beyond = b.subtract(offset, half);
    let ramp = b.add(c.get("band"), 0.15);
    let size = b.op(Op::Divide, [beyond.into(), ramp.into()]);
    let size = b.saturate(size);
    let size = b.multiply([1.0, 1.0, 1.0], size);
    filter(
        b,
        "effect.gaussian_blur",
        [
            ("image", image.into()),
            ("size", size.into()),
            ("radius", c.get("blur").into()),
        ],
    )
}

fn rgb_split(b: &mut Builder<'_>, c: &Wires, image: Wire) -> Wire {
    let at = uv(b);
    let size = b.input(Input::Size);
    let angle = c.get("angle");
    let across = b.op(Op::Cosine, [angle.into()]);
    let down = b.op(Op::Sine, [angle.into()]);
    let direction = {
        let node = b.with(
            NodeKind::Op(Op::Combine),
            [("x", across.into()), ("y", down.into())],
        );
        b.out(node, "xy")
    };
    let time = b.input(Input::Time);
    let tick = b.multiply(time, c.get("speed"));
    let tick = b.op(Op::Floor, [tick.into()]);
    let row = b.swizzle(&at, "y");
    let row = b.multiply(row, 24.0);
    let row = b.op(Op::Floor, [row.into()]);
    let seed = {
        let node = b.with(
            NodeKind::Op(Op::Combine),
            [("x", tick.into()), ("y", row.into())],
        );
        b.out(node, "xy")
    };
    let noise = b.op(Op::GradientNoise, [seed.into(), 3.7.into()]);
    let noise = b.subtract(noise, 0.5);
    let noise = b.multiply(noise, 4.0);
    let noise = b.multiply(noise, c.get("jitter"));
    let scale = b.add(noise, 1.0);
    let pixels = b.multiply(c.get("amount"), scale);
    let shift = b.multiply(direction, pixels);
    let shift = b.op(Op::Divide, [shift.into(), size.into()]);
    let ahead = b.add(&at, &shift);
    let behind = b.subtract(&at, shift);
    let red = b.with(
        NodeKind::Sample,
        [("image", (&image).into()), ("uv", ahead.into())],
    );
    let red = b.out(red, "rgb");
    let red = b.swizzle(red, "x");
    let blue = b.with(
        NodeKind::Sample,
        [("image", (&image).into()), ("uv", behind.into())],
    );
    let blue = b.out(blue, "rgb");
    let blue = b.swizzle(blue, "z");
    let green = b.swizzle(&image, "y");
    let node = b.with(
        NodeKind::Op(Op::Combine),
        [("x", red.into()), ("y", green.into()), ("z", blue.into())],
    );
    let split = b.out(node, "xyz");
    repaint(b, &image, split)
}

fn old_film(b: &mut Builder<'_>, c: &Wires, image: Wire) -> Wire {
    let color = rgb(b, &image);
    let tone = luminance(b, &color);
    let sepia = b.multiply([1.07, 0.94, 0.75], tone);
    let aged = b.lerp(color, sepia, c.get("age"));
    let fade = b.multiply(c.get("age"), 0.15);
    let kept = b.op(Op::OneMinus, [fade.into()]);
    let aged = b.multiply(aged, kept);
    let lift = b.multiply(c.get("age"), 0.08);
    let aged = b.add(aged, lift);
    let aged = repaint(b, &image, aged);
    let grain = b.multiply(c.get("grain"), 0.6);
    let grained = filter(
        b,
        "effect.film_grain",
        [
            ("image", aged.into()),
            ("amount", grain.into()),
            ("size", 1.6.into()),
        ],
    );
    let weave = b.multiply(c.get("flicker"), 3.0);
    let weaved = filter(
        b,
        "effect.gate_weave",
        [
            ("image", grained.into()),
            ("weave", weave.into()),
            ("flicker", c.get("flicker").into()),
        ],
    );
    let strength = b.multiply(c.get("vignette"), 0.8);
    filter(
        b,
        "effect.vignette",
        [("image", weaved.into()), ("strength", strength.into())],
    )
}

fn night_vision(b: &mut Builder<'_>, c: &Wires, image: Wire) -> Wire {
    let color = rgb(b, &image);
    let tone = luminance(b, &color);
    let tone = b.multiply(tone, c.get("gain"));
    let green = b.multiply(c.get("tint"), tone);
    let green = repaint(b, &image, green);
    let noisy = filter(
        b,
        "effect.film_grain",
        [
            ("image", green.into()),
            ("amount", c.get("noise").into()),
            ("size", 1.2.into()),
        ],
    );
    filter(
        b,
        "effect.vignette",
        [("image", noisy.into()), ("strength", 0.6.into())],
    )
}

fn paper(b: &mut Builder<'_>, c: &Wires, image: Wire) -> Wire {
    let texture = paper_grain(b, c.get("grain"));
    let tinted = b.multiply(c.get("color"), texture);
    let color = rgb(b, &image);
    let printed = b.multiply(&color, tinted);
    let mixed = b.lerp(color, printed, c.get("amount"));
    repaint(b, &image, mixed)
}

fn watercolor(b: &mut Builder<'_>, c: &Wires, image: Wire) -> Wire {
    let painted = filter(
        b,
        "effect.kuwahara",
        [
            ("image", (&image).into()),
            ("radius", c.get("radius").into()),
        ],
    );
    let color = rgb(b, &painted);
    let pooled = b.op(Op::Gamma, [(&color).into(), 1.6.into()]);
    let pigment = b.lerp(color, pooled, c.get("bleed"));
    let texture = paper_grain(b, 5.0);
    let printed = b.multiply(&pigment, texture);
    let mixed = b.lerp(pigment, printed, c.get("paper"));
    repaint(b, &image, mixed)
}
