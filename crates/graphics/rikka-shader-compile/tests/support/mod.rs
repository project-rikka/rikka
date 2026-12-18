mod graphs;
mod scene;

use std::sync::OnceLock;

use rikka_renderer::Renderer;
use rikka_renderer_3d::Three;
use rikka_renderer_3d::glam::{Vec2, Vec3, Vec4};
use rikka_renderer_3d::{Builds, Frame, Indices, MeshData, MeshId, ShaderCompiler};
use rikka_shader_compile::Material;
use rikka_shader_graph::{Graph, Library};

pub(crate) use graphs::{layered, one_layer};
pub(crate) use scene::{
    LIGHT, SIZE, alike, frame, lit, material, near, pixels, renderer, rgb, sphere, sphere_of,
    standard,
};

pub(crate) const SCREEN_HALF: f32 = 2.185_204;

pub(crate) fn quad(renderer: &mut Renderer, half: f32) -> MeshId {
    let positions = [
        Vec3::new(-half, half, 0.0),
        Vec3::new(half, half, 0.0),
        Vec3::new(half, -half, 0.0),
        Vec3::new(-half, -half, 0.0),
    ];
    renderer
        .three()
        .create_mesh(&MeshData {
            positions: &positions,
            normals: &[Vec3::Z; 4],
            tangents: &[Vec4::new(1.0, 0.0, 0.0, 1.0); 4],
            uvs: &[Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y],
            indices: Some(Indices::U32(&[0, 2, 1, 0, 3, 2])),
            ..MeshData::default()
        })
        .expect("a quad")
}

pub(crate) fn looked(frame: &mut Frame) {
    let mut look = rikka_test_renderer_3d::minimal_look();
    let sky = rikka_test_renderer_3d::sky_of(&mut look);
    sky.sun = 0.0;
    sky.moon = 0.0;
    rikka_test_renderer_3d::exposure_mut(&mut look).adaptation = 0.0;
    frame.look(look);
}

pub(crate) fn encoded(linear: f32) -> i32 {
    let c = linear.clamp(0.0, 1.0);
    let srgb = match c <= 0.003_130_8 {
        true => c * 12.92,
        false => 1.055 * c.powf(1.0 / 2.4) - 0.055,
    };
    (srgb * 255.0).round() as i32
}

pub(crate) fn compiler() -> &'static ShaderCompiler {
    static COMPILER: OnceLock<ShaderCompiler> = OnceLock::new();
    COMPILER.get_or_init(|| ShaderCompiler::with_builds(Builds::Drafts).expect("libslang loads"))
}

pub(crate) fn compiled(graph: &Graph, library: &Library) -> Material {
    graphs::compile(graph, library, compiler())
}
