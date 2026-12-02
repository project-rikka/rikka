use rikka_renderer::{Node, Renderer, Scene};
use rikka_renderer_3d::Error;
use rikka_renderer_3d::Three;
use rikka_renderer_3d::glam::{Mat4, Vec3};
use rikka_renderer_3d::{
    Background, BuiltinEffect, Camera, Composite, Draw, Effect, EffectId, EffectInput,
    EffectInstance, EffectOutput, EffectStep, Environment, Exposure, Frame, Grade, Light, Look,
    MaterialId, MeshId, ShaderCompiler, ShadowQuality, Tonemap, Viewport,
};
use rikka_types::{Color, Rect};

use crate::support::{SIZE, ambient_frame, flat, quad, renderer, viewport};

const PROBE: &str = r#"
import rikka;

struct Parameters {
    [Default(0.0)] uint mode;
    [Default(1.0)] float gain;
    float4 spare0;
    float4 spare1;
    float4 spare2;
    float4 spare3;
    float4 spare4;
    float4 spare5;
    float4 spare6;
    float4 spare7;
    float4 spare8;
    [Default(0.25, 0.5, 0.75, 1.0)] float4 marker;
};

struct Push {
    Parameters* parameters;
    uint source;
    uint normals;
    uint velocity;
    uint history;
    uint target;
    uint2 size;
};

[[vk::push_constant]] ConstantBuffer<Push> push;

[shader("compute")]
[numthreads(8, 8, 1)]
void probe(uint3 id: SV_DispatchThreadID) {
    int2 pixel = int2(id.xy);
    if (rikka_effect_outside(id.xy, push.size)) {
        return;
    }
    Parameters parameters = *push.parameters;
    float4 scene = rikka_effect_load(push.source, pixel);
    float4 written = scene;
    if (parameters.mode == 1u) {
        float4 normal = rikka_effect_load(push.normals, pixel);
        written = float4(normal.xyz * 0.5 + 0.5, 1.0) * normal.w;
    } else if (parameters.mode == 2u) {
        float4 velocity = rikka_effect_load(push.velocity, pixel);
        written = float4(saturate(abs(velocity.xy) * parameters.gain), 0.0, 1.0);
    } else if (parameters.mode == 3u) {
        written = lerp(scene, rikka_effect_load(push.history, pixel), 0.5);
    } else if (parameters.mode == 4u) {
        written = float4(parameters.marker.rgb, 1.0);
    }
    rikka_effect_store(push.target, pixel, written);
}
"#;

struct Wall {
    near: MeshId,
    far: MeshId,
    grey: MaterialId,
}

fn wall(renderer: &mut Renderer) -> Wall {
    Wall {
        near: quad(renderer, 1.0, 0.4),
        far: quad(renderer, 0.0, 4.0),
        grey: flat(renderer, [0.6, 0.6, 0.6, 1.0]),
    }
}

fn image() -> EffectInput {
    EffectInput::Input(Composite::IMAGE.to_owned())
}

fn compiler() -> ShaderCompiler {
    ShaderCompiler::new().expect("libslang loads")
}

fn look(effects: Vec<EffectInstance>) -> Look {
    placed(Vec::new(), effects)
}

fn placed(scene: Vec<EffectInstance>, display: Vec<EffectInstance>) -> Look {
    let mut look = rikka_test_renderer_3d::minimal_look();
    look.environment = Environment::None;
    let mut composite = Composite::new();
    composite.push(Exposure {
        adaptation: 0.0,
        ..Exposure::default()
    });
    for instance in scene {
        composite.push(instance);
    }
    composite.push(Grade::default());
    composite.push(Tonemap::default());
    for instance in display {
        composite.push(instance);
    }
    look.composite = composite;
    look
}

fn frame(scene: &Wall, look: Look, near_layers: u32) -> Frame {
    let mut frame = ambient_frame(0.0);
    frame
        .background(Background::Color(Vec3::ZERO))
        .ambient(Vec3::splat(0.4))
        .look(look);
    frame.light(
        Light::directional(-Vec3::Z)
            .intensity(2.0)
            .shadow(ShadowQuality::None),
    );
    frame.draw(Draw::new(scene.far, scene.grey).layers(1));
    frame.draw(
        Draw::new(scene.near, scene.grey)
            .transform(Mat4::from_translation(Vec3::new(-0.5, 0.0, 0.0)))
            .layers(near_layers),
    );
    frame
}

fn draw(renderer: &mut Renderer, viewport: &mut Viewport, frame: &Frame) -> Result<Vec<u8>, Error> {
    renderer.three().render(viewport, frame)?;
    let mut target = renderer.create_target(SIZE, SIZE)?;
    let mut scene = Scene::new();
    scene.set_background(Color::rgb(0.0, 0.0, 0.0));
    scene.insert(Node::image(
        Rect::new(0.0, 0.0, SIZE as f32, SIZE as f32),
        viewport.texture(),
    ));
    renderer.draw(&mut scene, &mut target)?;
    Ok(renderer.read_pixels(&mut target)?)
}

fn render(renderer: &mut Renderer, samples: u32, frame: &Frame) -> Result<Vec<u8>, Error> {
    let mut viewport = viewport(renderer, samples);
    draw(renderer, &mut viewport, frame)
}

fn rgb(pixels: &[u8], x: u32, y: u32) -> [i32; 3] {
    let at = ((y * SIZE + x) * 4) as usize;
    [0, 1, 2].map(|channel| i32::from(pixels[at + channel]))
}

fn luma(pixels: &[u8], x: u32, y: u32) -> i32 {
    let [r, g, b] = rgb(pixels, x, y);
    (2126 * r + 7152 * g + 722 * b) / 10000
}

fn create(renderer: &mut Renderer, effect: &Effect) -> EffectId {
    renderer
        .three()
        .create_effect(effect)
        .expect("the effect is valid")
}

fn probe(compiler: &ShaderCompiler) -> Effect {
    let code = compiler
        .effect_code("probe", PROBE, "probe")
        .expect("the probe compiles");
    Effect::new("probe").input(Composite::IMAGE).step(
        EffectStep::new(code)
            .read("source", image())
            .read("normals", EffectInput::Normals)
            .read("velocity", EffectInput::Velocity)
            .read("history", EffectInput::History)
            .write("target", EffectOutput::Image)
            .uniform("size", rikka_renderer_3d::EffectUniform::Size),
    )
}

#[test]
fn vignette_darkens_corners_before_and_after_the_tonemap() {
    let mut renderer = renderer();
    let scene = wall(&mut renderer);
    let plain = render(&mut renderer, 4, &frame(&scene, look(Vec::new()), 1)).expect("frame draws");
    let corner = (4, SIZE - 4);
    let centre = (SIZE / 2 + 20, SIZE / 2);
    let vignette = create(&mut renderer, &BuiltinEffect::Vignette.effect());
    let darkened = || vec![EffectInstance::new(vignette).set("strength", 1.0)];
    for (insertion, look) in [
        ("before", placed(darkened(), Vec::new())),
        ("after", placed(Vec::new(), darkened())),
    ] {
        let shaded = render(&mut renderer, 4, &frame(&scene, look, 1)).expect("frame draws");
        let plain_corner = luma(&plain, corner.0, corner.1);
        let dark_corner = luma(&shaded, corner.0, corner.1);
        assert!(
            dark_corner + 20 < plain_corner,
            "{insertion:?}: corner {dark_corner} vs {plain_corner}"
        );
        let plain_centre = luma(&plain, centre.0, centre.1);
        let kept_centre = luma(&shaded, centre.0, centre.1);
        assert!(
            (kept_centre - plain_centre).abs() <= 3,
            "{insertion:?}: centre {kept_centre} vs {plain_centre}"
        );
    }
}

#[test]
fn runtime_slang_effect_sees_normals_and_large_parameter_blocks() {
    let mut renderer = renderer();
    let compiler = compiler();
    let scene = wall(&mut renderer);
    let effect = create(&mut renderer, &probe(&compiler));
    let schema = renderer
        .three()
        .effect_schema(effect)
        .expect("the effect exists");
    assert!(
        schema.size() > 128,
        "parameter block is {} bytes",
        schema.size()
    );

    let shown = |renderer: &mut Renderer, mode: u32| {
        let effects = vec![EffectInstance::new(effect).set("mode", mode)];
        render(renderer, 1, &frame(&scene, look(effects), 1)).expect("frame draws")
    };
    let normals = shown(&mut renderer, 1);
    let [r, g, b] = rgb(&normals, SIZE / 2 + 30, SIZE / 2);
    assert!(
        (r - 128).abs() <= 3 && (g - 128).abs() <= 3 && b >= 250,
        "a wall facing +Z reads {r} {g} {b}"
    );

    let marked = shown(&mut renderer, 4);
    let [r, g, b] = rgb(&marked, SIZE / 2, SIZE / 2);
    assert!(
        (r - 64).abs() <= 2 && (g - 128).abs() <= 2 && (b - 191).abs() <= 2,
        "the parameter behind 144 bytes reads {r} {g} {b}"
    );
}

#[test]
fn velocity_and_history_follow_the_previous_frame() {
    let mut renderer = renderer();
    let compiler = compiler();
    let scene = wall(&mut renderer);
    let effect = create(&mut renderer, &probe(&compiler));
    let probe = |mode: u32| {
        vec![
            EffectInstance::new(effect)
                .set("mode", mode)
                .set("gain", 40.0),
        ]
    };
    let moved = |look: Look, shift: f32| {
        let mut frame = frame(&scene, look, 1);
        *frame.camera_mut() = Camera::look_at(
            Vec3::new(shift, 0.0, 3.0),
            Vec3::new(shift, 0.0, 0.0),
            Vec3::Y,
            1.0,
            1.0,
            0.05,
        );
        frame
    };
    let at = (SIZE / 2 + 30, SIZE / 2);

    let mut panning = viewport(&mut renderer, 1);
    let still = draw(&mut renderer, &mut panning, &moved(look(probe(2)), 0.0)).expect("draws");
    assert_eq!(rgb(&still, at.0, at.1)[0], 0, "a first frame has no motion");
    let panned = draw(&mut renderer, &mut panning, &moved(look(probe(2)), 0.2)).expect("draws");
    assert!(
        rgb(&panned, at.0, at.1)[0] > 60,
        "a panned camera moves the wall: {:?}",
        rgb(&panned, at.0, at.1)
    );

    let mut blending = viewport(&mut renderer, 1);
    let first = draw(
        &mut renderer,
        &mut blending,
        &frame(&scene, look(probe(3)), 1),
    )
    .expect("draws");
    let lit = luma(&first, at.0, at.1);
    assert!(lit > 40, "the wall shows on the first frame: {lit}");
    let mut empty = Frame::new(Camera::look_at(
        Vec3::new(0.0, 0.0, 3.0),
        Vec3::ZERO,
        Vec3::Y,
        1.0,
        1.0,
        0.05,
    ));
    empty
        .background(Background::Color(Vec3::ZERO))
        .outline(rikka_renderer_3d::Outline {
            enabled: false,
            ..Default::default()
        })
        .look(look(probe(3)));
    let second = draw(&mut renderer, &mut blending, &empty).expect("draws");
    let blended = luma(&second, at.0, at.1);
    assert!(
        (blended - lit / 2).abs() <= 4,
        "history blends half of the last frame: {blended} vs {lit}"
    );
}

#[test]
fn invalid_effects_are_refused() {
    let mut renderer = renderer();
    let compiler = compiler();
    let code = compiler
        .effect_code("probe", PROBE, "probe")
        .expect("the probe compiles");
    let step = || EffectStep::new(code.clone());
    let complete = |output: EffectOutput| {
        step()
            .read("source", image())
            .read("normals", EffectInput::Normals)
            .read("velocity", EffectInput::Velocity)
            .read("history", EffectInput::History)
            .write("target", output)
            .uniform("size", rikka_renderer_3d::EffectUniform::Size)
    };
    let refused: [(&str, Effect); 8] = [
        (
            "unknown member",
            Effect::new("member").input(Composite::IMAGE).step(
                step()
                    .read("missing", image())
                    .write("target", EffectOutput::Image),
            ),
        ),
        (
            "unbound push member",
            Effect::new("unbound").input(Composite::IMAGE).step(
                step()
                    .read("source", image())
                    .write("target", EffectOutput::Image),
            ),
        ),
        (
            "image bound to a vector",
            Effect::new("type").input(Composite::IMAGE).step(
                step()
                    .read("size", image())
                    .write("target", EffectOutput::Image),
            ),
        ),
        (
            "target read before written",
            Effect::new("order")
                .input(Composite::IMAGE)
                .target("blur", Default::default())
                .step(
                    step()
                        .read("source", EffectInput::Target("blur".into()))
                        .write("target", EffectOutput::Image),
                ),
        ),
        (
            "undeclared input",
            Effect::new("socket").step(complete(EffectOutput::Image)),
        ),
        (
            "input declared twice",
            Effect::new("twice")
                .input(Composite::IMAGE)
                .input(Composite::IMAGE)
                .step(complete(EffectOutput::Image)),
        ),
        (
            "image written twice",
            Effect::new("again")
                .input(Composite::IMAGE)
                .step(complete(EffectOutput::Image))
                .step(complete(EffectOutput::Image)),
        ),
        (
            "image never written",
            Effect::new("silent")
                .input(Composite::IMAGE)
                .target("kept", Default::default())
                .step(complete(EffectOutput::Target("kept".into()))),
        ),
    ];
    for (case, effect) in refused {
        let created = renderer.three().create_effect(&effect);
        assert!(
            matches!(created, Err(Error::Invalid(_) | Error::InvalidShader(_))),
            "{case}: {created:?}"
        );
    }
    let broken = compiler.effect_code(
        "broken",
        "import rikka; [shader(\"compute\")] [numthreads(8, 8, 1)] void main() { undeclared(); }",
        "main",
    );
    assert!(matches!(broken, Err(Error::Slang(_))), "{broken:?}");

    let scene = wall(&mut renderer);
    let tint = create(&mut renderer, &BuiltinEffect::LayerTint.effect());
    let rejected = [
        EffectInstance::new(tint).set("missing", 1.0),
        EffectInstance::new(tint).set("amount", [1.0, 0.0]),
    ];
    for instance in rejected {
        let drawn = render(
            &mut renderer,
            1,
            &frame(&scene, look(vec![instance.clone()]), 1),
        );
        assert!(
            matches!(drawn, Err(Error::Parameter(_))),
            "{instance:?}: {drawn:?}"
        );
    }
    assert!(
        renderer
            .three()
            .destroy_effect(tint)
            .expect("meshes are enabled")
    );
    let gone = render(
        &mut renderer,
        1,
        &frame(&scene, look(vec![EffectInstance::new(tint)]), 1),
    );
    assert!(matches!(gone, Err(Error::Unknown(_))), "{gone:?}");
}
