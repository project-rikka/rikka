use std::fmt::Write as _;

use rikka_color_lookup::ColorLookup;
use rikka_gpu::{Filtering, Pixels};
use rikka_renderer::{Node, Renderer, Scene, TextureId};
use rikka_renderer_3d::Three;
use rikka_renderer_3d::glam::{Mat4, Vec3};
use rikka_renderer_3d::{
    Antialiasing, Background, BuiltinEffect, Composite, Draw, Effect, EffectId, EffectInstance,
    EffectOutput, EffectStep, EffectUniform, Environment, Exposure, Frame, Grade, Light, Literal,
    Look, MaterialId, MeshId, ParameterKind, ShaderCompiler, ShadowQuality, TextureBinding,
    Tonemap, Value, ViewportConfig,
};
use rikka_slang::ParameterSpec;
use rikka_types::{Color, Rect};

use crate::support::{ambient_frame, flat, quad, renderer};

const SIZE: u32 = 256;

const PATTERN: &str = r#"
import rikka;

struct Parameters {
    [Options("card|ramp|edge|noisy_edge|soft_edge|dots|grey_ramp")] uint pattern;
    [Default(1.0)] float gain;
};

struct Push {
    Parameters* parameters;
    uint target;
    uint2 size;
};

[[vk::push_constant]] ConstantBuffer<Push> push;

float noise(int2 pixel) {
    return rikka_effect_random(uint3(uint(pixel.x), uint(pixel.y), 77u)) - 0.5;
}

[shader("compute")]
[numthreads(8, 8, 1)]
void paint(uint3 id: SV_DispatchThreadID) {
    int2 pixel = int2(id.xy);
    if (rikka_effect_outside(id.xy, push.size)) {
        return;
    }
    float2 extent = float2(push.size - 1u);
    float2 unit = float2(pixel) / extent;
    float3 rgb;
    switch (push.parameters.pattern) {
    case 0u: {
        bool checker = ((pixel.x / 16) + (pixel.y / 16)) % 2 == 0;
        rgb = float3(unit.x, unit.y, 1.0 - unit.x) * (checker ? 1.0 : 0.45) + noise(pixel) * 0.05;
        break;
    }
    case 1u:
        rgb = float3(unit.x, unit.y, 0.5 * (unit.x + unit.y));
        break;
    case 2u:
        rgb = float3(unit.x < 0.5 ? 0.25 : 0.75);
        break;
    case 3u:
        rgb = float3((unit.x < 0.5 ? 0.25 : 0.75) + noise(pixel) * 0.2);
        break;
    case 4u:
        rgb = float3(lerp(0.3, 0.7, smoothstep(-2.0, 2.0, float(pixel.x) - extent.x * 0.5)));
        break;
    case 5u: {
        bool corner = all(pixel >= int2(40)) && all(pixel < int2(56));
        bool middle = all(pixel >= int2(120)) && all(pixel < int2(136));
        rgb = float3(corner || middle ? 1.0 : 0.0);
        break;
    }
    default:
        rgb = float3(unit.x);
        break;
    }
    rikka_effect_store(push.target, pixel, float4(max(rgb, float3(0.0)) * push.parameters.gain, 1.0));
}
"#;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Placement {
    Scene,
    Display,
}

type Placed = (Placement, EffectInstance);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pattern {
    Ramp,
}

impl Pattern {
    fn option(self) -> &'static str {
        match self {
            Pattern::Ramp => "ramp",
        }
    }
}

struct Stage {
    renderer: rikka_test_renderer::TestRenderer,
    near: MeshId,
    far: MeshId,
    grey: MaterialId,
    pattern: EffectId,
}

type Image = Vec<u8>;

impl Stage {
    fn new() -> Stage {
        let mut renderer = renderer();
        let compiler = ShaderCompiler::new().expect("libslang loads");
        let code = compiler
            .effect_code("pattern", PATTERN, "paint")
            .expect("the pattern compiles");
        let effect = Effect::new("pattern").input(Composite::IMAGE).step(
            EffectStep::new(code)
                .write("target", EffectOutput::Image)
                .uniform("size", EffectUniform::Size),
        );
        let pattern = renderer
            .three()
            .create_effect(&effect)
            .expect("the pattern is valid");
        let near = quad(&mut renderer, 1.0, 0.4);
        let far = quad(&mut renderer, 0.0, 4.0);
        let grey = flat(&mut renderer, [0.6, 0.6, 0.6, 1.0]);
        Stage {
            renderer,
            near,
            far,
            grey,
            pattern,
        }
    }

    fn create(&mut self, builtin: BuiltinEffect) -> (EffectId, Placement) {
        let id = self
            .renderer
            .three()
            .create_effect(&builtin.effect())
            .expect("built-in effects are valid");
        let placement = match builtin.is_display_referred() {
            true => Placement::Display,
            false => Placement::Scene,
        };
        (id, placement)
    }

    fn pattern(&self, pattern: Pattern, placement: Placement, gain: f32) -> Placed {
        let instance = EffectInstance::new(self.pattern)
            .set("pattern", Value::Enum(pattern.option().into()))
            .set("gain", gain);
        (placement, instance)
    }

    fn frame(&self, effects: Vec<Placed>, near_layers: u32, time: f32) -> Frame {
        self.scene(fixed_look(effects), near_layers, self.grey, time)
    }

    fn scene(&self, look: Look, near_layers: u32, near: MaterialId, time: f32) -> Frame {
        let mut frame = ambient_frame(0.0);
        let background = match look.environment {
            Environment::Sky(_) => Background::Sky,
            Environment::None | Environment::Image(_) => Background::Color(Vec3::ZERO),
        };
        frame
            .background(background)
            .ambient(Vec3::splat(0.4))
            .time(time)
            .look(look);
        frame.light(
            Light::directional(-Vec3::Z)
                .intensity(2.0)
                .shadow(ShadowQuality::None),
        );
        frame.draw(Draw::new(self.far, self.grey).layers(1));
        frame.draw(
            Draw::new(self.near, near)
                .transform(Mat4::from_translation(Vec3::new(-0.5, 0.0, 0.0)))
                .layers(near_layers),
        );
        frame
    }

    fn shoot(&mut self, frame: &Frame) -> Image {
        self.shoot_with(frame, Antialiasing::Multisample)
    }

    fn shoot_with(&mut self, frame: &Frame, antialiasing: Antialiasing) -> Image {
        let renderer: &mut Renderer = &mut self.renderer;
        let mut viewport = renderer
            .three()
            .create_viewport(ViewportConfig::new(SIZE, SIZE).antialiasing(antialiasing))
            .expect("a viewport");
        renderer
            .three()
            .render(&mut viewport, frame)
            .expect("the frame draws");
        let mut target = renderer.create_target(SIZE, SIZE).expect("a target");
        let mut scene = Scene::new();
        scene.set_background(Color::rgb(0.0, 0.0, 0.0));
        scene.insert(Node::image(
            Rect::new(0.0, 0.0, SIZE as f32, SIZE as f32),
            viewport.texture(),
        ));
        renderer
            .draw(&mut scene, &mut target)
            .expect("the 2D frame draws");
        renderer.read_pixels(&mut target).expect("pixels come back")
    }

    fn lookup(&mut self, text: &str) -> TextureId {
        let parsed = ColorLookup::parse(text).expect("a valid table");
        self.renderer
            .uploads()
            .create_color_lookup(&parsed)
            .expect("the table uploads")
    }
}

fn composite(adaptation: f32, effects: Vec<Placed>) -> Composite {
    let mut composite = Composite::new();
    composite.push(Exposure {
        adaptation,
        ..Exposure::default()
    });
    let (scene, display): (Vec<_>, Vec<_>) = effects
        .into_iter()
        .partition(|(placement, _)| *placement == Placement::Scene);
    for (_, instance) in scene {
        composite.push(instance);
    }
    composite.push(Grade::default());
    composite.push(Tonemap::default());
    for (_, instance) in display {
        composite.push(instance);
    }
    composite
}

fn fixed_look(effects: Vec<Placed>) -> Look {
    let mut look = rikka_test_renderer_3d::minimal_look();
    look.environment = Environment::None;
    look.composite = composite(0.0, effects);
    look
}

fn rgb(image: &[u8], x: u32, y: u32) -> [i32; 3] {
    let at = ((y * SIZE + x) * 4) as usize;
    [0, 1, 2].map(|channel| i32::from(image[at + channel]))
}

fn cube(size: usize, map: impl Fn([f32; 3]) -> [f32; 3]) -> String {
    let mut text = format!("TITLE \"test\"\nLUT_3D_SIZE {size}\n");
    let last = (size - 1) as f32;
    for blue in 0..size {
        for green in 0..size {
            for red in 0..size {
                let [r, g, b] = map([red as f32 / last, green as f32 / last, blue as f32 / last]);
                writeln!(text, "{r:.7} {g:.7} {b:.7}").expect("write to String");
            }
        }
    }
    text
}

fn table(texture: TextureId) -> Value {
    Value::Texture(Some(TextureBinding::new(texture, Filtering::NearestClamp)))
}

#[test]
fn builtin_effects_compile_with_bounded_schemas() {
    let mut stage = Stage::new();
    for builtin in BuiltinEffect::ALL {
        assert_eq!(BuiltinEffect::from_name(builtin.name()), Some(builtin));
        let (id, _) = stage.create(builtin);
        let schema = stage
            .renderer
            .three()
            .effect_schema(id)
            .expect("the effect exists");
        assert!(
            !schema.parameters().is_empty(),
            "{builtin:?} has no parameters"
        );
        for spec in schema.parameters() {
            let numbers = match spec.default {
                Literal::Float(value) => vec![value],
                Literal::Vec2(values) => values.to_vec(),
                Literal::Vec3(values) => values.to_vec(),
                Literal::Vec4(values) => values.to_vec(),
                Literal::Int(value) => vec![value as f32],
                _ => Vec::new(),
            };
            let colour = matches!(spec.kind, ParameterKind::Color { .. });
            match spec.range {
                Some(range) => assert!(
                    numbers
                        .iter()
                        .all(|value| (range.low..=range.high).contains(value)),
                    "{builtin:?}.{}: default {:?} outside {range:?}",
                    spec.name,
                    spec.default
                ),
                None => assert!(
                    numbers.is_empty() || colour,
                    "{builtin:?}.{} has no range",
                    spec.name
                ),
            }
            if let (ParameterKind::Enum { options }, Literal::Enum(index)) =
                (&spec.kind, spec.default)
            {
                assert!(
                    (index as usize) < options.len(),
                    "{builtin:?}.{}",
                    spec.name
                );
            }
        }
    }
}

fn changed(spec: &ParameterSpec, dirt: TextureId) -> Value {
    let middle = |value: f32| match spec.range {
        Some(range) => 0.5 * (range.low + range.high) + 0.01 * (range.high - range.low),
        None => value + 0.25,
    };
    match (&spec.kind, spec.default) {
        (ParameterKind::Enum { options }, _) => {
            Value::Enum(options.last().expect("options").clone())
        }
        (ParameterKind::Texture { .. }, _) => table(dirt),
        (_, Literal::Float(value)) => Value::Float(middle(value)),
        (_, Literal::Vec2(values)) => Value::Vec2(values.map(middle).into()),
        (_, Literal::Vec3(values)) => Value::Vec3(values.map(middle).into()),
        (_, Literal::Vec4(values)) => Value::Vec4(values.map(middle).into()),
        (_, Literal::Int(value)) => Value::Int(match spec.range {
            Some(range) => ((range.low + range.high) * 0.5) as i32,
            None => value + 1,
        }),
        (_, Literal::UInt(value)) => Value::UInt(value + 1),
        (_, Literal::Bool(value)) => Value::Bool(!value),
        (kind, literal) => panic!("{}: unexpected {kind:?} {literal:?}", spec.name),
    }
}

#[test]
fn one_builtin_effect_per_family_draws_with_every_parameter_changed() {
    let mut stage = Stage::new();
    let dirt = stage
        .renderer
        .uploads()
        .create(Pixels::rgba8(1, 1, vec![255, 255, 255, 255]))
        .expect("a texture");
    let mut families = Vec::new();
    for builtin in BuiltinEffect::ALL {
        if families.contains(&builtin.family()) {
            continue;
        }
        families.push(builtin.family());
        let (id, placement) = stage.create(builtin);
        let schema = stage
            .renderer
            .three()
            .effect_schema(id)
            .expect("the effect exists");
        let instance = schema
            .parameters()
            .iter()
            .fold(EffectInstance::new(id), |instance, spec| {
                instance.set(spec.name.as_str(), changed(spec, dirt))
            });
        let shown = stage.frame(vec![(placement, instance)], 2, 0.5);
        stage.shoot(&shown);
    }
}

#[test]
fn color_lookup_identity_is_lossless_and_tables_map_exactly() {
    let mut stage = Stage::new();
    let (lookup, insertion) = stage.create(BuiltinEffect::ColorLookup);
    let ramp = stage.pattern(Pattern::Ramp, insertion, 1.0);
    let plain = stage.shoot(&stage.frame(vec![ramp.clone()], 1, 0.0));
    let identity_small = stage.lookup(&cube(17, |rgb| rgb));
    let identity_large = stage.lookup(&cube(65, |rgb| rgb));
    let swapped = stage.lookup(&cube(33, |[r, g, b]| [b, r, g]));
    let cases: [(&str, TextureId, &str, bool); 7] = [
        ("17³ identity", identity_small, "direct", false),
        ("65³ identity", identity_large, "direct", false),
        ("log shaper identity", identity_large, "log", false),
        ("ACEScct shaper identity", identity_large, "acescct", false),
        ("LogC3 shaper identity", identity_large, "logc3", false),
        ("sRGB shaper identity", identity_small, "srgb", false),
        ("33³ channel rotation", swapped, "direct", true),
    ];
    for (case, texture, shaper, rotated) in cases {
        let effects = vec![
            ramp.clone(),
            (
                insertion,
                EffectInstance::new(lookup)
                    .set("table", table(texture))
                    .set("shaper.mode", Value::Enum(shaper.into())),
            ),
        ];
        let looked = stage.shoot(&stage.frame(effects, 1, 0.0));
        for y in (0..SIZE).step_by(7) {
            for x in (0..SIZE).step_by(5) {
                let [r, g, b] = rgb(&plain, x, y);
                let expected = match rotated {
                    true => [b, r, g],
                    false => [r, g, b],
                };
                let found = rgb(&looked, x, y);
                let tolerance = match shaper {
                    "log" | "acescct" | "logc3" => 2,
                    _ => 1,
                };
                assert!(
                    expected
                        .iter()
                        .zip(found)
                        .all(|(e, f)| (e - f).abs() <= tolerance),
                    "{case} at {x},{y}: {found:?} instead of {expected:?}"
                );
            }
        }
    }
}
