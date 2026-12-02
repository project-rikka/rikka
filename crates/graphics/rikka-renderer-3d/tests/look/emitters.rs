use rikka_renderer::{Node, Renderer, Scene};
use rikka_renderer_3d::Three;
use rikka_renderer_3d::glam::{Mat4, Vec2, Vec3};
use rikka_renderer_3d::{
    Antialiasing, Appearance, Background, Burst, Camera, Composite, Curve, Emission, Emitter,
    EmitterShape, EmitterTrack, Environment, Exposure, Forces, Frame, Grade, Launch, Look,
    Operation, Outline, ParticleBlend, ParticleLighting, ParticleShape, STANDARD_GRAVITY, Tonemap,
    Viewport, ViewportConfig,
};
use rikka_types::{Color, Rect};

const SIZE: u32 = 96;
const GLOW: f32 = 4.0;
const BRIGHT: f32 = 40.0;

fn renderer() -> rikka_test_renderer::TestRenderer {
    rikka_test_renderer::renderer_3d("rikka-emitter-test")
        .expect("a Vulkan 1.3 device with the mesh feature set is required for these tests")
}

fn camera() -> Camera {
    Camera::look_at(
        Vec3::new(0.0, 1.0, 4.0),
        Vec3::new(0.0, 1.0, 0.0),
        Vec3::Y,
        1.0,
        1.0,
        0.05,
    )
}

fn look(emitters: Vec<Emitter>) -> Look {
    let mut look = rikka_test_renderer_3d::minimal_look();
    look.environment = Environment::None;
    look.composite = composite([], []);
    look.emitters = emitters;
    look
}

fn steady_exposure() -> Exposure {
    Exposure {
        adaptation: 0.0,
        ..Exposure::default()
    }
}

fn composite(
    scene: impl IntoIterator<Item = Operation>,
    display: impl IntoIterator<Item = Operation>,
) -> Composite {
    let mut composite = Composite::new();
    composite.push(steady_exposure());
    for operation in scene {
        composite.push(operation);
    }
    composite.push(Grade::default());
    composite.push(Tonemap::default());
    for operation in display {
        composite.push(operation);
    }
    composite
}

fn frame(look: Look, time: f32) -> Frame {
    let mut frame = Frame::new(camera());
    frame
        .background(Background::Color(Vec3::ZERO))
        .ambient(Vec3::splat(0.3))
        .time(time)
        .look(look)
        .outline(Outline {
            enabled: false,
            ..Outline::default()
        });
    frame
}

fn viewport(renderer: &mut Renderer, antialiasing: Antialiasing) -> Viewport {
    renderer
        .three()
        .create_viewport(
            ViewportConfig::new(SIZE, SIZE)
                .samples(1)
                .antialiasing(antialiasing),
        )
        .expect("a viewport")
}

fn render(renderer: &mut Renderer, viewport: &mut Viewport, frame: &Frame) -> Vec<u8> {
    renderer
        .three()
        .render(viewport, frame)
        .expect("a 3D frame draws");
    let mut target = renderer
        .create_target(SIZE, SIZE)
        .expect("an offscreen target");
    let mut scene = Scene::new();
    scene.set_background(Color::rgb(0.0, 0.0, 0.0));
    scene.insert(Node::image(
        Rect::new(0.0, 0.0, SIZE as f32, SIZE as f32),
        viewport.texture(),
    ));
    renderer
        .draw(&mut scene, &mut target)
        .expect("a 2D frame draws");
    renderer.read_pixels(&mut target).expect("pixels come back")
}

fn shoot(renderer: &mut Renderer, frame: &Frame) -> Vec<u8> {
    let mut viewport = viewport(renderer, Antialiasing::Multisample);
    render(renderer, &mut viewport, frame)
}

fn rgb(pixels: &[u8], x: u32, y: u32) -> [f32; 3] {
    let at = ((y * SIZE + x) * 4) as usize;
    [
        pixels[at] as f32,
        pixels[at + 1] as f32,
        pixels[at + 2] as f32,
    ]
}

fn brightness(pixels: &[u8], x: u32, y: u32) -> f32 {
    let [r, g, b] = rgb(pixels, x, y);
    (r + g + b) / 3.0
}

fn centroid(pixels: &[u8]) -> Option<Vec2> {
    let mut sum = Vec2::ZERO;
    let mut weight = 0.0;
    for y in 0..SIZE {
        for x in 0..SIZE {
            let value = brightness(pixels, x, y);
            if value > BRIGHT {
                sum += Vec2::new(x as f32 + 0.5, y as f32 + 0.5) * value;
                weight += value;
            }
        }
    }
    (weight > 0.0).then(|| sum / weight)
}

fn project(position: Vec3) -> Vec2 {
    let clip = camera().view_projection() * position.extend(1.0);
    let ndc = clip.truncate().truncate() / clip.w;
    (ndc * 0.5 + 0.5) * SIZE as f32
}

fn glowing(size: f32) -> Appearance {
    Appearance {
        shape: ParticleShape::Disc,
        size: Curve::constant(size),
        opacity: Curve::constant(1.0),
        emission: Curve::constant(GLOW),
        softness: 0.001,
        blend: ParticleBlend::Additive,
        ..Appearance::default()
    }
}

fn thrown(burst: f32) -> Emitter {
    Emitter {
        shape: EmitterShape::Point,
        track: EmitterTrack::fixed(Mat4::from_translation(Vec3::new(-1.0, 0.4, 0.0))),
        emission: Emission {
            rate: 0.0,
            bursts: vec![Burst::new(burst, 1)],
            lifetime: 1.2,
            ..Emission::default()
        },
        launch: Launch {
            speed: 0.0,
            velocity: Vec3::new(1.6, 3.2, 0.0),
            ..Launch::default()
        },
        forces: Forces {
            gravity: STANDARD_GRAVITY,
            drag: 0.8,
            wind: Vec3::new(0.5, 0.0, 0.0),
            ..Forces::default()
        },
        appearance: glowing(0.08),
        lighting: ParticleLighting::Unlit,
        bloom: false,
        ..Emitter::default()
    }
}

#[test]
fn emitter_frames_depend_only_on_time() {
    let mut renderer = renderer();
    let mut sparks = Emitter::sparks(1.0, 4.0, Vec3::new(0.4, 0.0, 0.0));
    sparks.forces.turbulence.strength = 0.3;
    let snow = Emitter::snow(0.4, Vec3::new(2.0, 2.0, 2.0), Vec3::new(0.3, 0.0, 0.0));
    let petals = Emitter::petals(1.0, Vec3::new(1.5, 2.0, 1.5), Vec3::ZERO);
    let look = look(vec![sparks, snow, petals]);
    let at = 1.0;

    let first = shoot(&mut renderer, &frame(look.clone(), at));
    let again = shoot(&mut renderer, &frame(look.clone(), at));
    assert_eq!(first, again, "the same time draws the same pixels");
    assert!(
        (0..SIZE * SIZE).any(|pixel| brightness(&first, pixel % SIZE, pixel / SIZE) > BRIGHT),
        "the emitters draw something"
    );

    for path in [[0.2, at], [3.0, at]] {
        let mut viewport = viewport(&mut renderer, Antialiasing::Multisample);
        let mut last = Vec::new();
        for time in path {
            last = render(&mut renderer, &mut viewport, &frame(look.clone(), time));
        }
        assert_eq!(first, last, "time {at} reached through {path:?}");
    }
}

#[test]
fn particles_follow_the_closed_form_and_live_their_lifetime() {
    let mut renderer = renderer();
    let emitter = thrown(0.5);
    let look = look(vec![emitter.clone()]);
    for time in [0.4, 1.8] {
        assert!(emitter.particle(0, time).is_none());
        let pixels = shoot(&mut renderer, &frame(look.clone(), time));
        assert_eq!(centroid(&pixels), None, "nothing is drawn at {time}");
    }
    for time in [0.75, 1.0, 1.25] {
        let state = emitter.particle(0, time).expect("the burst particle lives");
        assert!((state.age - (time - 0.5)).abs() < 1e-5);
        let expected = project(state.position);
        let pixels = shoot(&mut renderer, &frame(look.clone(), time));
        let drawn = centroid(&pixels).expect("the particle is drawn");
        assert!(
            drawn.distance(expected) < 0.75,
            "at {time}: drawn at {drawn}, closed form at {expected}"
        );
    }
}
