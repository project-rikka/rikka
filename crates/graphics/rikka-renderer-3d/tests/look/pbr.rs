use rikka_renderer::{Node, Renderer, Scene};
use rikka_renderer_3d::Three;
use rikka_renderer_3d::glam::Vec3;
use rikka_renderer_3d::{
    Antialiasing, Background, BuiltinTemplate, Camera, Draw, Environment, Frame, Look,
    MaterialDesc, MaterialId, MaterialTemplate, Outline, ToneMapping, ViewportConfig,
};
use rikka_test_renderer::TestRenderer;
use rikka_types::{Color, Rect};

const SIZE: u32 = 96;
const GREY: f32 = 0.45;

fn renderer() -> TestRenderer {
    rikka_test_renderer::renderer_3d("rikka-pbr-test")
        .expect("a Vulkan 1.3 device with the mesh feature set is required for these tests")
}

fn standard() -> MaterialDesc {
    MaterialDesc::new(&MaterialTemplate::builtin(BuiltinTemplate::Standard))
}

fn material(renderer: &mut Renderer, desc: MaterialDesc) -> MaterialId {
    renderer.three().create_material(desc).expect("a material")
}

fn look() -> Look {
    let mut look = Look {
        environment: Environment::None,
        ..rikka_test_renderer_3d::minimal_look()
    };
    rikka_test_renderer_3d::exposure_mut(&mut look).adaptation = 0.0;
    look.shadows.screen.strength = 0.0;
    look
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

fn frame(background: Vec3, ambient: Vec3) -> Frame {
    let mut frame = Frame::new(camera());
    frame
        .background(Background::Color(background))
        .ambient(ambient)
        .tone_mapping(ToneMapping::Clamp)
        .time(1.0)
        .look(look())
        .outline(Outline {
            enabled: false,
            ..Outline::default()
        });
    frame
}

const SETTLING_FRAMES: usize = 24;

fn read(renderer: &mut Renderer, frame: &Frame) -> Vec<u8> {
    read_with(renderer, frame, Antialiasing::Multisample)
}

fn read_with(renderer: &mut Renderer, frame: &Frame, antialiasing: Antialiasing) -> Vec<u8> {
    let frames = match antialiasing {
        Antialiasing::Multisample => 2,
        Antialiasing::Temporal | Antialiasing::Upscale(_) => SETTLING_FRAMES,
    };
    read_after(renderer, frame, antialiasing, frames)
}

fn read_after(
    renderer: &mut Renderer,
    frame: &Frame,
    antialiasing: Antialiasing,
    frames: usize,
) -> Vec<u8> {
    let mut viewport = renderer
        .three()
        .create_viewport(
            ViewportConfig::new(SIZE, SIZE)
                .samples(1)
                .antialiasing(antialiasing),
        )
        .expect("a viewport");
    for _ in 0..frames {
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

fn brightness(pixels: &[u8], (x, y): (usize, usize)) -> f32 {
    let i = (y * SIZE as usize + x) * 4;
    (pixels[i] as f32 + pixels[i + 1] as f32 + pixels[i + 2] as f32) / 3.0
}

fn pixel_of(world: Vec3) -> (usize, usize) {
    let clip = camera().view_projection() * world.extend(1.0);
    let ndc = clip.truncate() / clip.w;
    let x = (ndc.x * 0.5 + 0.5) * SIZE as f32;
    let y = (ndc.y * 0.5 + 0.5) * SIZE as f32;
    (x as usize, y as usize)
}

#[test]
fn white_furnace_hides_energy_preserving_standard_materials() {
    let mut renderer = renderer();
    let ball = rikka_test_renderer_3d::sphere(&mut renderer, 0.8, 48).expect("a sphere");
    let white = |desc: MaterialDesc| desc.with("base_color", Vec3::ONE);
    let cases: Vec<(String, MaterialDesc)> =
        [0.0f32, 0.02, 0.05, 0.1, 0.15, 0.2, 0.25, 0.5, 0.75, 1.0]
            .into_iter()
            .flat_map(|roughness| {
                let rough = |desc: MaterialDesc| desc.with("specular_roughness", roughness);
                [
                    ("dielectric", white(standard()).and_then(rough)),
                    (
                        "metal",
                        white(standard())
                            .and_then(rough)
                            .and_then(|desc| desc.with("base_metalness", 1.0)),
                    ),
                    (
                        "rough diffuse",
                        white(standard())
                            .and_then(rough)
                            .and_then(|desc| desc.with("base_diffuse_roughness", 1.0)),
                    ),
                    (
                        "coated",
                        white(standard()).and_then(rough).and_then(|desc| {
                            desc.with("coat_weight", 1.0)?
                                .with("coat_roughness", roughness)?
                                .with("coat_darkening", 0.0)
                        }),
                    ),
                    (
                        "fuzz",
                        white(standard()).and_then(rough).and_then(|desc| {
                            desc.with("fuzz_weight", 1.0)?
                                .with("fuzz_roughness", roughness)
                        }),
                    ),
                ]
                .map(|(name, desc)| {
                    (
                        format!("{name} at roughness {roughness}"),
                        desc.expect("standard parameters"),
                    )
                })
            })
            .collect();
    let background = Vec3::splat(GREY);
    let centre = pixel_of(Vec3::ZERO);
    let rim = pixel_of(Vec3::new(0.55, 0.0, 0.58));
    let mut failures = Vec::new();
    for (name, desc) in cases {
        let id = material(&mut renderer, desc);
        let mut lit = frame(background, background);
        lit.draw(Draw::new(ball, id));
        let pixels = read(&mut renderer, &lit);
        let expected = brightness(&pixels, (2, 2));
        for (place, at) in [("centre", centre), ("rim", rim)] {
            let seen = brightness(&pixels, at);
            if (seen - expected).abs() > 0.035 * expected {
                failures.push(format!("{name}: {place} {seen:.1} against {expected:.1}"));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}
