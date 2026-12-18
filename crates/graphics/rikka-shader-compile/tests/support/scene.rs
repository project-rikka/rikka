use rikka_renderer::{Node, Renderer, Scene};
use rikka_renderer_3d::Three;
use rikka_renderer_3d::glam::Vec3;
use rikka_renderer_3d::{
    Background, BuiltinTemplate, Camera, Draw, Frame, Light, MaterialDesc, MaterialId,
    MaterialTemplate, MeshId, Outline, ShadowQuality, ToneMapping, Value, ViewportConfig,
};
use rikka_test_renderer::TestRenderer;
use rikka_types::{Color, Rect};

pub(crate) const SIZE: u32 = 64;

pub(crate) const LIGHT: Vec3 = Vec3::new(-1.0, -0.3, -1.0);

pub(crate) fn renderer() -> TestRenderer {
    rikka_test_renderer::renderer_3d("rikka-shader-compile-test")
        .expect("a Vulkan 1.3 device with the mesh feature set is required for these tests")
}

pub(crate) fn frame() -> Frame {
    let mut frame = Frame::new(Camera::look_at(
        Vec3::new(0.0, 0.0, 4.0),
        Vec3::ZERO,
        Vec3::Y,
        1.0,
        1.0,
        0.05,
    ));
    frame
        .background(Background::Color(Vec3::ZERO))
        .ambient(Vec3::splat(0.2))
        .tone_mapping(ToneMapping::Clamp)
        .outline(Outline {
            enabled: false,
            ..Outline::default()
        });
    frame
}

pub(crate) fn pixels(renderer: &mut Renderer, frame: &Frame) -> Vec<u8> {
    let mut viewport = renderer
        .three()
        .create_viewport(ViewportConfig::new(SIZE, SIZE).samples(1))
        .expect("a viewport");
    renderer
        .three()
        .render(&mut viewport, frame)
        .expect("a 3D frame draws");
    let mut target = renderer.create_target(SIZE, SIZE).expect("a target");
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

pub(crate) fn rgb(pixels: &[u8], x: u32, y: u32) -> [i32; 3] {
    let at = ((y * SIZE + x) * 4) as usize;
    [0, 1, 2].map(|channel| i32::from(pixels[at + channel]))
}

pub(crate) fn near(found: [i32; 3], expected: [i32; 3], tolerance: i32) -> bool {
    found
        .iter()
        .zip(expected)
        .all(|(found, expected)| (found - expected).abs() <= tolerance)
}

pub(crate) fn alike(a: &[u8], b: &[u8], tolerance: i32) -> Option<(u32, u32)> {
    (0..SIZE * SIZE)
        .map(|at| (at % SIZE, at / SIZE))
        .find(|(x, y)| !near(rgb(a, *x, *y), rgb(b, *x, *y), tolerance))
}

pub(crate) fn material(renderer: &mut Renderer, desc: MaterialDesc) -> MaterialId {
    renderer.three().create_material(desc).expect("a material")
}

pub(crate) fn lit(mesh: MeshId, materials: &[MaterialId], light: Vec3) -> Frame {
    let mut frame = frame();
    frame.light(
        Light::directional(light)
            .intensity(2.0)
            .shadow(ShadowQuality::None),
    );
    for material in materials {
        frame.draw(Draw::new(mesh, *material));
    }
    frame
}

pub(crate) fn sphere(renderer: &mut Renderer) -> MeshId {
    rikka_test_renderer_3d::sphere(renderer, 1.2, 24).expect("a sphere")
}

pub(crate) fn sphere_of(renderer: &mut Renderer, materials: &[MaterialId], light: Vec3) -> Vec<u8> {
    let mesh = sphere(renderer);
    pixels(renderer, &lit(mesh, materials, light))
}

pub(crate) fn standard(renderer: &mut Renderer, values: &[(&str, Value)]) -> Vec<u8> {
    let template = MaterialTemplate::builtin(BuiltinTemplate::Standard);
    let desc = values
        .iter()
        .try_fold(MaterialDesc::new(&template), |desc, (name, value)| {
            desc.with(name, value.clone())
        })
        .expect("standard parameters");
    let drawn = material(renderer, desc);
    sphere_of(renderer, &[drawn], LIGHT)
}
