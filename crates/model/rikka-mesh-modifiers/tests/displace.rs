use glam::{Vec3, Vec4};
use rikka_mesh_modifiers::{
    Displace, DisplaceDirection, Texture, TextureCoordinates, TextureRef, TextureSample,
};
use rikka_polymesh::Polymesh;

use crate::support::{Probe, Scene, assert_close, grid, oracle, placement, run_in, with_uvs};

struct LinearBlend;

impl Texture for LinearBlend {
    fn sample(&self, coordinate: Vec3) -> TextureSample {
        let intensity = (1.0 + coordinate.x) / 2.0;
        TextureSample {
            intensity,
            color: Vec4::new(intensity, intensity, intensity, 1.0),
        }
    }
}

fn masked_grid() -> Polymesh {
    let mut mesh = with_uvs(grid());
    let mask = mesh.vertex_groups.add("Mask");
    mesh.vertex_groups.ensure_weights(mesh.point_count());
    for point in 0..mesh.point_count() {
        mesh.vertex_groups
            .set_weight(point, mask, point as f32 / 8.0);
    }
    mesh
}

#[test]
fn displace_matches_blender() {
    let textured = Some(TextureRef::new(0));
    let cases: [(Displace, &str); 3] = [
        (
            Displace {
                strength: 0.5,
                mid_level: 0.25,
                ..Displace::default()
            },
            "DISPLACE_NORMAL",
        ),
        (
            Displace {
                texture: textured,
                direction: DisplaceDirection::Z,
                strength: 0.7,
                mid_level: 0.4,
                ..Displace::default()
            },
            "DISPLACE_TEXTURE_LOCAL",
        ),
        (
            Displace {
                texture: textured,
                texture_coords: TextureCoordinates::Uv,
                direction: DisplaceDirection::Y,
                strength: 0.4,
                ..Displace::default()
            },
            "DISPLACE_TEXTURE_UV",
        ),
    ];
    let scene = Scene {
        matrix: placement([0.3, -0.2, 0.1], [0.4, 0.0, 0.7], [1.0, 1.5, 1.0]),
        textures: vec![Box::new(LinearBlend)],
        ..Scene::default()
    };
    for (displace, name) in cases {
        let probe: Probe = oracle("scene", name);
        let evaluated = run_in(&masked_grid(), displace, &scene).mesh;
        assert_close(&evaluated.positions, &probe.positions);
    }
}
