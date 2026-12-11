use animator_garment::hang_point;
use rikka_model_core::glam::{Quat, Vec3};
use rikka_model_core::{Material, Mesh, Model, ModelBuilder, Submesh, Vertices};

use crate::support::model_of;

fn soup(triangles: &[[Vec3; 3]]) -> Model {
    let positions: Vec<Vec3> = triangles.iter().flatten().copied().collect();
    let indices: Vec<u32> = (0..positions.len() as u32).collect();
    let count = positions.len();
    let mesh = Mesh {
        vertices: Vertices {
            normals: vec![Vec3::Z; count],
            positions,
            ..Vertices::default()
        },
        submeshes: vec![Submesh {
            name: "body".into(),
            first_index: 0,
            index_count: indices.len() as u32,
            material: None,
            bounds: Default::default(),
        }],
        indices,
        ..Mesh::new("body")
    };
    model_of(mesh, Material::new("wood"))
}

fn slab(from: Vec3, to: Vec3, thickness: f32) -> [[Vec3; 3]; 2] {
    let up = Vec3::Y * thickness;
    [[from, to, to + up], [from, to + up, from + up]]
}

fn turned(triangles: Vec<[Vec3; 3]>, turn: Quat) -> Vec<[Vec3; 3]> {
    triangles
        .into_iter()
        .map(|triangle| triangle.map(|at| turn * at))
        .collect()
}

fn hanger() -> Vec<[Vec3; 3]> {
    let apex = Vec3::new(0.0, 0.08, 0.0);
    let mut triangles = Vec::new();
    triangles.extend(slab(Vec3::new(-0.22, 0.0, 0.0), apex, 0.01));
    triangles.extend(slab(apex, Vec3::new(0.22, 0.0, 0.0), 0.01));
    triangles.extend(slab(
        Vec3::new(-0.2, -0.12, 0.0),
        Vec3::new(0.2, -0.12, 0.0),
        0.005,
    ));
    triangles.extend([
        [
            Vec3::new(-0.004, 0.09, 0.0),
            Vec3::new(0.004, 0.09, 0.0),
            Vec3::new(0.004, 0.2, 0.0),
        ],
        [
            Vec3::new(-0.004, 0.09, 0.0),
            Vec3::new(0.004, 0.2, 0.0),
            Vec3::new(-0.004, 0.2, 0.0),
        ],
    ]);
    triangles
}

fn rack() -> Vec<[Vec3; 3]> {
    let mut triangles = Vec::new();
    triangles.extend(slab(
        Vec3::new(-0.5, 1.5, 0.0),
        Vec3::new(0.5, 1.5, 0.0),
        0.03,
    ));
    for x in [-0.5, 0.5] {
        triangles.extend([
            [
                Vec3::new(x - 0.01, 0.0, 0.0),
                Vec3::new(x + 0.01, 0.0, 0.0),
                Vec3::new(x + 0.01, 1.5, 0.0),
            ],
            [
                Vec3::new(x - 0.01, 0.0, 0.0),
                Vec3::new(x + 0.01, 1.5, 0.0),
                Vec3::new(x - 0.01, 1.5, 0.0),
            ],
        ]);
    }
    triangles
}

#[test]
fn hangers_hang_from_their_shoulders_not_their_hook() {
    let point = hang_point(&soup(&hanger())).expect("a hang point");
    assert!(point.x.abs() < 0.01, "{point}");
    assert!(
        point.y > 0.0 && point.y < 0.08,
        "the shoulder line, below the hook: {point}"
    );
    let side = hang_point(&soup(&turned(hanger(), Quat::from_rotation_y(1.2)))).expect("turned");
    assert!((side.y - point.y).abs() < 0.01, "{side} {point}");
}

#[test]
fn bars_hang_from_their_top_centre() {
    let point = hang_point(&soup(&rack())).expect("a hang point");
    assert!(point.x.abs() < 0.01, "{point}");
    assert!((point.y - 1.53).abs() < 0.01, "{point}");
    let along = hang_point(&soup(&turned(
        rack(),
        Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
    )))
    .expect("along z");
    assert!(
        along.z.abs() < 0.01 && (along.y - 1.53).abs() < 0.01,
        "{along}"
    );
}

#[test]
fn models_without_triangles_have_no_hang_point() {
    let empty = ModelBuilder::new().finish().expect("an empty model");
    assert!(hang_point(&empty).is_none());
}
