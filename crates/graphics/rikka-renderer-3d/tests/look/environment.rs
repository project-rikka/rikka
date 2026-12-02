use std::f32::consts::{PI, TAU};

use rikka_gpu::{Pixels, TextureId};
use rikka_renderer::{Node, Renderer, Scene};
use rikka_renderer_3d::Three;
use rikka_renderer_3d::glam::Vec3;
use rikka_renderer_3d::{
    Antialiasing, Background, BuiltinTemplate, Camera, Composite, Draw, Environment,
    EnvironmentImage, Error, Exposure, Frame, Grade, Look, MaterialDesc, MaterialId,
    MaterialTemplate, MeshId, Outline, Tone, ToneMapping, Tonemap, ViewportConfig,
};
use rikka_test_renderer::TestRenderer;
use rikka_types::{Color, Rect, srgb};

const SIZE: u32 = 96;
const WIDTH: u32 = 1024;
const HEIGHT: u32 = 512;
const RADIUS: f32 = 0.8;

fn renderer() -> TestRenderer {
    rikka_test_renderer::renderer_3d("rikka-environment-test")
        .expect("a Vulkan 1.3 device with the mesh feature set is required for these tests")
}

fn texel_direction(x: u32, y: u32) -> Vec3 {
    let polar = PI * (y as f32 + 0.5) / HEIGHT as f32;
    let azimuth = TAU * (x as f32 + 0.5) / WIDTH as f32 - PI;
    Vec3::new(
        polar.sin() * azimuth.sin(),
        polar.cos(),
        -polar.sin() * azimuth.cos(),
    )
}

fn texels(radiance: impl Fn(Vec3) -> Vec3) -> Vec<f32> {
    (0..HEIGHT)
        .flat_map(|y| (0..WIDTH).map(move |x| (x, y)))
        .flat_map(|(x, y)| radiance(texel_direction(x, y)).extend(1.0).to_array())
        .collect()
}

fn upload(renderer: &Renderer, pixels: &[f32]) -> TextureId {
    renderer
        .uploads()
        .create(Pixels::rgba32f(WIDTH, HEIGHT, pixels))
        .expect("the panorama uploads")
}

fn camera() -> Camera {
    Camera::look_at(
        Vec3::new(0.0, 0.0, 4.0),
        Vec3::ZERO,
        Vec3::Y,
        0.6,
        1.0,
        0.05,
    )
}

fn look(environment: Environment) -> Look {
    let mut look = rikka_test_renderer_3d::minimal_look();
    look.environment = environment;
    look.shadows.screen.strength = 0.0;
    let mut composite = Composite::new();
    composite.push(Exposure {
        adaptation: 0.0,
        ..Exposure::default()
    });
    composite.push(Grade {
        contrast: 1.0,
        vibrance: 0.0,
        night: 0.0,
        ..Grade::default()
    });
    composite.push(Tonemap::new(Tone::Clamp));
    look.composite = composite;
    look
}

fn frame(look: Look, background: Background, draws: &[Draw]) -> Frame {
    let mut frame = Frame::new(camera());
    frame
        .background(background)
        .ambient(Vec3::ZERO)
        .tone_mapping(ToneMapping::Clamp)
        .time(1.0)
        .look(look)
        .outline(Outline {
            enabled: false,
            ..Outline::default()
        });
    frame.draws(draws.iter().cloned());
    frame
}

fn shoot(renderer: &mut Renderer, frame: &Frame) -> Vec<u8> {
    let mut viewport = renderer
        .three()
        .create_viewport(
            ViewportConfig::new(SIZE, SIZE)
                .samples(1)
                .antialiasing(Antialiasing::Multisample),
        )
        .expect("a viewport");
    for _ in 0..2 {
        renderer
            .three()
            .render(&mut viewport, frame)
            .expect("a 3D frame draws");
    }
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

fn linear(pixels: &[u8], (x, y): (usize, usize)) -> Vec3 {
    let mut sum = Vec3::ZERO;
    for dy in 0..3 {
        for dx in 0..3 {
            let i = ((y + dy - 1) * SIZE as usize + x + dx - 1) * 4;
            sum += Vec3::from_array(
                [pixels[i], pixels[i + 1], pixels[i + 2]]
                    .map(|level| srgb::to_linear(f32::from(level) / 255.0)),
            );
        }
    }
    sum / 9.0
}

fn pixel_of(world: Vec3) -> (usize, usize) {
    let clip = camera().view_projection() * world.extend(1.0);
    let ndc = clip.truncate() / clip.w;
    (
        ((ndc.x * 0.5 + 0.5) * SIZE as f32) as usize,
        ((ndc.y * 0.5 + 0.5) * SIZE as f32) as usize,
    )
}

fn on_sphere(normal: Vec3) -> (usize, usize) {
    pixel_of(normal.normalize() * RADIUS)
}

const CORNER: (usize, usize) = (4, 4);

fn standard(renderer: &mut Renderer, edit: impl Fn(MaterialDesc) -> MaterialDesc) -> MaterialId {
    let desc = MaterialDesc::new(&MaterialTemplate::builtin(BuiltinTemplate::Standard))
        .with("base_color", Vec3::ONE)
        .expect("standard parameters");
    renderer
        .three()
        .create_material(edit(desc))
        .expect("a material")
}

fn set(desc: MaterialDesc, name: &str, value: f32) -> MaterialDesc {
    desc.with(name, value).expect("standard parameters")
}

fn diffuse(renderer: &mut Renderer) -> MaterialId {
    standard(renderer, |desc| set(desc, "specular_weight", 0.0))
}

fn metal(renderer: &mut Renderer, roughness: f32) -> MaterialId {
    standard(renderer, |desc| {
        set(
            set(desc, "base_metalness", 1.0),
            "specular_roughness",
            roughness,
        )
    })
}

fn ball(renderer: &mut Renderer) -> MeshId {
    rikka_test_renderer_3d::sphere(renderer, RADIUS, 48).expect("a sphere")
}

fn image(texture: TextureId, intensity: f32) -> EnvironmentImage {
    EnvironmentImage {
        intensity,
        ..EnvironmentImage::new(texture)
    }
}

fn close(seen: f32, expected: f32, tolerance: f32) -> bool {
    (seen - expected).abs() <= tolerance
}

#[test]
fn uniform_panorama_lights_white_spheres_to_its_own_radiance() {
    let mut renderer = renderer();
    let ball = ball(&mut renderer);
    let texture = upload(&renderer, &texels(|_| Vec3::ONE));
    let lit = Environment::Image(image(texture, 0.5));
    let materials = [
        ("diffuse", diffuse(&mut renderer)),
        ("mirror", metal(&mut renderer, 0.0)),
        ("polished metal", metal(&mut renderer, 0.3)),
        ("rough metal", metal(&mut renderer, 1.0)),
        (
            "dielectric",
            standard(&mut renderer, |desc| set(desc, "specular_roughness", 0.4)),
        ),
    ];
    let mut failures = Vec::new();
    for (name, material) in materials {
        let pixels = shoot(
            &mut renderer,
            &frame(look(lit), Background::Sky, &[Draw::new(ball, material)]),
        );
        let background = linear(&pixels, CORNER).x;
        if !close(background, 0.5, 0.02) {
            failures.push(format!("{name}: background {background:.3}"));
        }
        for normal in [
            Vec3::Z,
            Vec3::new(0.6, 0.5, 0.62),
            Vec3::new(-0.7, -0.3, 0.65),
        ] {
            let seen = linear(&pixels, on_sphere(normal));
            if !close(seen.x, 0.5, 0.03) || !close(seen.z, 0.5, 0.03) {
                failures.push(format!("{name}: {normal} shows {seen:.3}"));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");

    renderer.uploads().destroy(texture);
    let mut viewport = renderer
        .three()
        .create_viewport(ViewportConfig::new(SIZE, SIZE))
        .expect("a viewport");
    let refused = renderer
        .three()
        .render(&mut viewport, &frame(look(lit), Background::Sky, &[]));
    assert!(
        matches!(refused, Err(Error::Gpu(rikka_renderer::Error::Unknown(_)))),
        "a destroyed panorama gave {refused:?}"
    );
}
