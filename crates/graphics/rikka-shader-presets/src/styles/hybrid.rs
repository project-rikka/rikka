use std::f32::consts::PI;

use rikka_shader_graph::{Builder, Error, Graph, GraphKind, Library, Op, Wire};
use rikka_slang::TextureKind;

use super::blocks;
use super::kit;
use super::layers::{Bundle, Control, Source, Wires};
use super::realistic::{self, Lobes};
use crate::{Family, Preset};

pub(super) fn presets() -> Vec<Preset> {
    vec![Preset {
        key: "hybrid",
        title: "PBR-toon hybrid",
        summary: "Physically based at stylization 0, cel at 1: one slider turns diffuse into two tones, highlights into crisp shapes and ambient flat, each by its own share, and fades in an outline; a shadow ramp and a light-side depth rim (Wuthering Waves style) are optional.",
        family: Family::Stylized,
        build: hybrid,
    }]
}

pub const SHADING_CONTROLS: &[Control] = &[
    Control::unit("stylization", "Stylization", 0.5)
        .group("stylization")
        .primary(),
    Control::unit("stylize_diffuse", "Diffuse share", 1.0).group("stylization"),
    Control::unit("stylize_specular", "Specular share", 1.0).group("stylization"),
    Control::unit("stylize_ambient", "Ambient share", 1.0).group("stylization"),
    Control::unit("band_edge", "Shadow edge", 0.5)
        .group("cel")
        .primary(),
    Control::number("band_softness", "Edge softness", 0.04)
        .soft(0.0, 0.5)
        .group("cel")
        .primary(),
    Control::color("shade_tint", "Shade tint", [1.0, 1.0, 1.0])
        .group("cel")
        .primary(),
    Control::unit("highlight_edge", "Highlight edge", 0.5).group("cel"),
    Control::number("highlight_softness", "Highlight softness", 0.05)
        .soft(0.0, 0.5)
        .group("cel"),
    Control::texture("ramp_texture", "Shadow ramp", TextureKind::Ramp).group("cel"),
    Control::unit("ramp_strength", "Ramp share", 0.0).group("cel"),
    Control::number("rim_width", "Width (pixels)", 3.0)
        .soft(0.0, 12.0)
        .group("rim"),
    Control::color("rim_color", "Colour", [1.0, 1.0, 1.0]).group("rim"),
    Control::number("rim_strength", "Strength", 0.0)
        .soft(0.0, 4.0)
        .group("rim"),
];

struct Shares {
    diffuse: Wire,
    specular: Wire,
    ambient: Wire,
    blend: Wire,
}

fn shares(builder: &mut Builder<'_>, controls: &Wires) -> Shares {
    builder.frame("Stylization", |b| {
        let master = controls.get("stylization");
        let mut share = |name: &str| b.multiply(master, controls.get(name));
        let diffuse = share("stylize_diffuse");
        let specular = share("stylize_specular");
        let ambient = share("stylize_ambient");
        let either = kit::maximum(b, &specular, &ambient);
        let blend = kit::maximum(b, &diffuse, either);
        Shares {
            diffuse,
            specular,
            ambient,
            blend,
        }
    })
}

fn hybrid(library: &Library) -> Result<Graph, Error> {
    let mut b = Builder::new(GraphKind::Material, library);
    let controls = Wires::read(&mut b, Source::Parameters, SHADING_CONTROLS);
    shading(&mut b, &controls).finish(&mut b);
    b.finish()
}

pub fn shading(builder: &mut Builder<'_>, controls: &Wires) -> Bundle {
    let b = builder;
    blocks::define_cel_band(b);
    blocks::define_light_rim(b);
    let lobes = Lobes {
        anisotropy: true,
        coat: true,
        fuzz: true,
        ..Lobes::NONE
    };
    let physical = realistic::openpbr(b, lobes, &realistic::PLAIN);
    let shares = shares(b, controls);
    let shade = b.frame("Cel shape", |b| {
        let imported = b.parameter(super::shade_color([0.55, 0.55, 0.65]));
        b.multiply(imported, controls.get("shade_tint"))
    });
    let edge = controls.get("band_edge");
    let softness = controls.get("band_softness");
    let highlight_edge = controls.get("highlight_edge");
    let highlight_softness = controls.get("highlight_softness");
    let (diffuse_albedo, f0) = b.frame("Diffuse and reflectance", |b| {
        let dielectric = kit::one_minus(b, &physical.metalness);
        let diffuse = b.multiply(&physical.albedo, dielectric);
        let f0 = b.lerp([0.04, 0.04, 0.04], &physical.albedo, &physical.metalness);
        let f0 = b.multiply(f0, &physical.specular);
        (diffuse, f0)
    });
    let normal = &physical.normal;
    let direct = b.frame("Stylized light (per light)", |b| {
        let light = kit::node(b, "light.sample", [("normal", normal.into())]);
        let radiance = b.out(light, "color");
        let falloff = b.out(light, "attenuation");
        let irradiance = b.out(light, "irradiance");
        let visible = kit::value(b, "light.shadow", "visibility", []);
        let physical_diffuse = b.multiply(&irradiance, &visible);
        let wrapped = kit::value(b, "npr.wrap", "value", [("normal", normal.into())]);
        let response = b.multiply(wrapped, &visible);
        let ramp = kit::value(
            b,
            "npr.ramp",
            "rgb",
            [
                ("texture", controls.get("ramp_texture").into()),
                ("u", (&response).into()),
            ],
        );
        let shade = b.lerp(&shade, ramp, controls.get("ramp_strength"));
        let tone = blocks::cel_tone(
            b,
            [
                ("value", response.into()),
                ("edge", edge.into()),
                ("softness", softness.into()),
                ("shade", shade.into()),
            ],
        );
        let cel_diffuse = b.multiply(tone, &falloff);
        let diffuse = b.lerp(physical_diffuse, cel_diffuse, &shares.diffuse);
        let diffuse = b.multiply(diffuse, &diffuse_albedo);
        let diffuse = b.multiply(diffuse, 1.0 / PI);

        let reflected = kit::value(
            b,
            "npr.toon_ggx",
            "value",
            [
                ("normal", normal.into()),
                ("roughness", (&physical.roughness).into()),
                ("f0", (&f0).into()),
            ],
        );
        let physical_specular = b.multiply(reflected, 0.25);
        let physical_specular = b.multiply(physical_specular, &irradiance);
        let physical_specular = b.multiply(physical_specular, &visible);
        let lobe = kit::value(
            b,
            "npr.toon_ggx",
            "value",
            [
                ("normal", normal.into()),
                ("roughness", (&physical.roughness).into()),
                ("f0", [1.0, 1.0, 1.0].into()),
            ],
        );
        let lobe = kit::channel(b, &lobe, "x");
        let rough = b.op(
            Op::Clamp,
            [(&physical.roughness).into(), 0.02.into(), 1.0.into()],
        );
        let alpha = b.multiply(&rough, &rough);
        let alpha2 = b.multiply(&alpha, &alpha);
        let spread = b.multiply(alpha2, PI);
        let peak = b.op(Op::Reciprocal, [spread.clone().into()]);
        let normalized = b.multiply(lobe, spread);
        let half = b.multiply(highlight_softness, 0.5);
        let low = b.subtract(highlight_edge, &half);
        let high = b.add(highlight_edge, half);
        let crisp = b.smoothstep(low, high, normalized);
        let shadowed = kit::value(
            b,
            "npr.toon_step",
            "value",
            [("value", visible.into()), ("feather", softness.into())],
        );
        let cel_specular = b.multiply(&f0, crisp);
        let cel_specular = b.multiply(cel_specular, peak);
        let cel_specular = b.multiply(cel_specular, 0.25);
        let cel_specular = b.multiply(cel_specular, &falloff);
        let cel_specular = b.multiply(cel_specular, shadowed);
        let specular = b.lerp(physical_specular, cel_specular, &shares.specular);
        let lit = b.add(diffuse, specular);
        b.multiply(lit, radiance)
    });
    let rim = b.frame("Light-side depth rim", |b| {
        let found = blocks::depth_rim(b, normal, controls.get("rim_width"));
        blocks::light_rim(
            b,
            [
                ("rim", found.into()),
                ("normal", normal.into()),
                ("color", controls.get("rim_color").into()),
                ("strength", controls.get("rim_strength").into()),
            ],
        )
    });
    let direct = b.add(direct, rim);
    let ambient = b.frame("Stylized ambient", |b| {
        let indirect = kit::node(
            b,
            "light.indirect",
            [
                ("normal", normal.into()),
                ("roughness", (&physical.roughness).into()),
                ("albedo", (&diffuse_albedo).into()),
                ("occlusion", (&physical.occlusion).into()),
            ],
        );
        let scene = b.out(indirect, "diffuse");
        let reflection = b.out(indirect, "reflection");
        let even = kit::value(
            b,
            "light.environment",
            "equalized",
            [("normal", normal.into()), ("equalization", 1.0.into())],
        );
        let even = b.multiply(even, &physical.occlusion);
        let diffuse = b.lerp(scene, even, &shares.ambient);
        let diffuse = b.multiply(diffuse, &diffuse_albedo);
        let specular = b.multiply(reflection, &f0);
        b.add(diffuse, specular)
    });
    let styled = kit::lighting(b, &direct, &ambient);
    let glow = kit::emission(b, &physical.emission);
    let styled = kit::add_shader(b, &styled, &glow);
    let surface = kit::mix_shader(b, &physical.shader, &styled, &shares.blend);
    let line = super::outline(b, &physical.albedo, 0.0015, [0.2, 0.17, 0.2]);
    let outline_width = b.multiply(line.width, &shares.blend);
    Bundle {
        surface,
        alpha: physical.alpha,
        outline: line.shader,
        outline_width,
    }
}
