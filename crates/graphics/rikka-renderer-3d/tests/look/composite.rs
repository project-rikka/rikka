use rikka_renderer::Renderer;
use rikka_renderer_3d::glam::Vec3;
use rikka_renderer_3d::{
    Background, Composite, CompositeInput, CompositeNode, Draw, Effect, EffectId, EffectInput,
    EffectInstance, EffectOutput, EffectStep, EffectUniform, Error, Exposure, Frame, Grade, Light,
    Look, MaterialId, MeshId, Operation, RenderLayer, ShaderCompiler, ShadowQuality, Three,
    Tonemap,
};

use crate::support::{SIZE, ambient_frame, flat, quad, read, renderer, viewport};

const SPLIT: &str = r#"
import rikka;

struct Push {
    uint left;
    uint right;
    uint target;
    uint2 size;
};

[[vk::push_constant]] ConstantBuffer<Push> push;

[shader("compute")]
[numthreads(8, 8, 1)]
void split(uint3 id: SV_DispatchThreadID) {
    int2 pixel = int2(id.xy);
    if (rikka_effect_outside(id.xy, push.size)) {
        return;
    }
    uint chosen = id.x < push.size.x / 2u ? push.left : push.right;
    rikka_effect_store(push.target, pixel, rikka_effect_load(chosen, pixel));
}
"#;

fn plain_look() -> Look {
    let mut look = rikka_test_renderer_3d::minimal_look();
    rikka_test_renderer_3d::sky_of(&mut look).hour = 0.0;
    rikka_test_renderer_3d::sky_of(&mut look).moon = 0.0;
    rikka_test_renderer_3d::exposure_mut(&mut look).adaptation = 0.0;
    look
}

fn lit_frame(look: Look, light: f32, time: f32) -> Frame {
    let mut frame = ambient_frame(0.0);
    lit(&mut frame, look, light, time);
    frame
}

fn lit(frame: &mut Frame, look: Look, light: f32, time: f32) {
    frame
        .background(Background::Color(Vec3::ZERO))
        .ambient(Vec3::ZERO)
        .time(time)
        .look(look);
    frame.light(
        Light::directional(-Vec3::Z)
            .intensity(light)
            .shadow(ShadowQuality::None),
    );
}

fn luma(pixels: &[u8], x: u32, y: u32) -> f32 {
    let at = ((y * SIZE + x) * 4) as usize;
    0.2126 * f32::from(pixels[at])
        + 0.7152 * f32::from(pixels[at + 1])
        + 0.0722 * f32::from(pixels[at + 2])
}

struct Scene {
    wall: MeshId,
    grey: MaterialId,
}

fn wall(renderer: &mut Renderer) -> Scene {
    Scene {
        wall: quad(renderer, 0.0, 4.0),
        grey: flat(renderer, [0.5, 0.5, 0.5, 1.0]),
    }
}

fn render_wall(
    renderer: &mut Renderer,
    scene: &Scene,
    look: Look,
    light: f32,
    time: f32,
) -> Vec<u8> {
    let mut viewport = viewport(renderer, 1);
    let mut frame = lit_frame(look, light, time);
    frame.draw(Draw::new(scene.wall, scene.grey));
    read(renderer, &mut viewport, &frame)
}

fn attempt(renderer: &mut Renderer, scene: &Scene, look: Look) -> Result<(), Error> {
    let mut viewport = viewport(renderer, 1);
    let mut frame = lit_frame(look, 1.0, 0.0);
    frame.draw(Draw::new(scene.wall, scene.grey));
    renderer.three().render(&mut viewport, &frame)
}

fn effect(
    renderer: &mut Renderer,
    source: &str,
    entry: &str,
    sockets: &[(&str, &str)],
    history: bool,
) -> EffectId {
    let compiler = ShaderCompiler::new().expect("libslang loads");
    let code = compiler
        .effect_code(entry, source, entry)
        .expect("the test effect compiles");
    let mut step = EffectStep::new(code)
        .write("target", EffectOutput::Image)
        .uniform("size", EffectUniform::Size);
    let mut effect = Effect::new(entry);
    for &(member, socket) in sockets {
        step = step.read(member, EffectInput::Input(socket.to_owned()));
        effect = effect.input(socket);
    }
    if history {
        step = step.read("history", EffectInput::History);
    }
    renderer
        .three()
        .create_effect(&effect.step(step))
        .expect("the test effect is valid")
}

fn graded(composite: &mut Composite) -> usize {
    composite.push(Exposure {
        adaptation: 0.0,
        ..Exposure::default()
    });
    composite.push(Grade::default());
    composite.push(Tonemap::default())
}

fn with(composite: Composite) -> Look {
    Look {
        composite,
        ..plain_look()
    }
}

#[test]
fn auto_exposure_narrows_brightness_gap() {
    let mut renderer = renderer();
    let scene = wall(&mut renderer);
    let fixed = plain_look();
    let mut automatic = plain_look();
    rikka_test_renderer_3d::exposure_mut(&mut automatic).adaptation = 1.0;
    let center = SIZE / 2;
    let mut shown = |look: &Look, light: f32| {
        luma(
            &render_wall(&mut renderer, &scene, look.clone(), light, 0.0),
            center,
            center,
        )
    };
    let fixed_dark = shown(&fixed, 0.05);
    let fixed_bright = shown(&fixed, 5.0);
    let auto_dark = shown(&automatic, 0.05);
    let auto_bright = shown(&automatic, 5.0);
    assert!(fixed_bright - fixed_dark > auto_bright - auto_dark + 30.0);
    assert!(auto_dark > fixed_dark + 20.0, "{auto_dark} {fixed_dark}");
    assert!(auto_bright > auto_dark, "night stays darker than day");
}

#[test]
fn invalid_composites_are_refused() {
    let mut renderer = renderer();
    let scene = wall(&mut renderer);
    let split = effect(
        &mut renderer,
        SPLIT,
        "split",
        &[("left", "left"), ("right", "right")],
        false,
    );
    let image = CompositeInput::Layer(RenderLayer::Image);
    let node = |key: u64, operation: Operation, inputs: &[(&str, CompositeInput)]| CompositeNode {
        key,
        operation,
        inputs: inputs
            .iter()
            .map(|&(name, input)| (name.to_owned(), input))
            .collect(),
    };
    let tone = || Operation::Tonemap(Tonemap::default());
    let composite = |nodes: Vec<CompositeNode>| Composite {
        nodes,
        output: CompositeInput::Node(0),
    };
    let cases = [
        (
            "a link forward",
            composite(vec![
                node(0, tone(), &[(Composite::IMAGE, CompositeInput::Node(1))]),
                node(1, tone(), &[(Composite::IMAGE, image)]),
            ]),
        ),
        (
            "a link to itself",
            composite(vec![node(
                0,
                tone(),
                &[(Composite::IMAGE, CompositeInput::Node(0))],
            )]),
        ),
        (
            "an unknown socket",
            composite(vec![node(
                0,
                tone(),
                &[(Composite::IMAGE, image), ("colour", image)],
            )]),
        ),
        ("a missing image", composite(vec![node(0, tone(), &[])])),
        (
            "a socket wired twice",
            composite(vec![node(
                0,
                tone(),
                &[(Composite::IMAGE, image), (Composite::IMAGE, image)],
            )]),
        ),
        (
            "a key used twice",
            composite(vec![
                node(3, tone(), &[(Composite::IMAGE, image)]),
                node(3, tone(), &[(Composite::IMAGE, CompositeInput::Node(0))]),
            ]),
        ),
        (
            "an output beyond the nodes",
            Composite {
                output: CompositeInput::Node(4),
                ..composite(vec![node(0, tone(), &[(Composite::IMAGE, image)])])
            },
        ),
        (
            "an unwired effect input",
            composite(vec![node(
                0,
                Operation::Effect(EffectInstance::new(split)),
                &[("left", image)],
            )]),
        ),
    ];
    for (case, composite) in cases {
        let drawn = attempt(&mut renderer, &scene, with(composite));
        assert!(matches!(drawn, Err(Error::Invalid(_))), "{case}: {drawn:?}");
    }
    assert!(
        renderer
            .three()
            .destroy_effect(split)
            .expect("meshes are enabled")
    );
    let mut gone = Composite::new();
    graded(&mut gone);
    gone.push(EffectInstance::new(split));
    let drawn = attempt(&mut renderer, &scene, with(gone));
    assert!(matches!(drawn, Err(Error::Unknown(_))), "{drawn:?}");
}
