use glam::{Mat4, Vec2, Vec3};
use rikka_mesh_edit::{CircleFill, EditMesh, Primitive};
use serde::Deserialize;

use crate::support::{TOLERANCE, checked, micro2, micro3, oracle};

const FILE: &str = "primitives";

#[derive(Deserialize)]
struct Expected {
    verts: Vec<[i32; 3]>,
    faces: Vec<Vec<u32>>,
    uvs: Vec<[i32; 2]>,
}

fn added(primitive: Primitive) -> rikka_polymesh::Polymesh {
    let mut mesh = EditMesh::new();
    mesh.add_primitive(&primitive, Mat4::IDENTITY, true)
        .expect("primitive");
    checked(&mesh);
    mesh.to_polymesh()
}

fn assert_exact(mesh: &rikka_polymesh::Polymesh, expected: &Expected, name: &str) {
    let faces: Vec<Vec<u32>> = (0..mesh.face_count())
        .map(|face| mesh.face_verts(face).to_vec())
        .collect();
    assert_eq!(faces, expected.faces, "{name} faces");
    assert_eq!(
        mesh.positions.len(),
        expected.verts.len(),
        "{name} vertex count"
    );
    for (index, (position, expected)) in mesh.positions.iter().zip(&expected.verts).enumerate() {
        assert!(
            position.distance(micro3(expected)) < TOLERANCE,
            "{name} vertex {index}: {position} != {expected:?}"
        );
    }
    if !expected.uvs.is_empty() {
        let uvs = mesh.active_uv_map().expect("uv map");
        for (index, (uv, expected)) in uvs.iter().zip(&expected.uvs).enumerate() {
            assert!(
                uv.distance(micro2(expected)) < TOLERANCE,
                "{name} uv {index}: {uv} != {expected:?}"
            );
        }
    }
}

fn unmatched_corners(mesh: &rikka_polymesh::Polymesh, expected: &Expected) -> usize {
    let ours_uvs = mesh.active_uv_map().expect("uv map");
    let mut theirs: Vec<(Vec3, Vec2)> = expected
        .faces
        .iter()
        .flat_map(|face| face.iter())
        .zip(&expected.uvs)
        .map(|(&vert, uv)| (micro3(&expected.verts[vert as usize]), micro2(uv)))
        .collect();
    let mut unmatched = 0;
    for corner in 0..mesh.corner_count() {
        let position = mesh.positions[mesh.corner_verts[corner] as usize];
        let uv = ours_uvs[corner];
        match theirs.iter().position(|&(other, other_uv)| {
            other.distance(position) < TOLERANCE && other_uv.distance(uv) < TOLERANCE
        }) {
            Some(found) => {
                theirs.swap_remove(found);
            }
            None => unmatched += 1,
        }
    }
    unmatched + theirs.len()
}

#[test]
fn simple_primitives_match_blender_layout() {
    let cases = [
        (
            Primitive::Grid {
                x_subdivisions: 3,
                y_subdivisions: 2,
                size: 2.0,
            },
            "PRIM_GRID",
        ),
        (Primitive::Cube { size: 2.0 }, "PRIM_CUBE"),
        (
            Primitive::Circle {
                vertices: 6,
                radius: 1.0,
                fill: CircleFill::TriangleFan,
            },
            "PRIM_CIRCLE_FAN",
        ),
        (
            Primitive::Cylinder {
                vertices: 5,
                radius: 1.0,
                depth: 2.0,
                cap: CircleFill::Ngon,
            },
            "PRIM_CYL_NGON",
        ),
        (
            Primitive::Cone {
                vertices: 5,
                radius_bottom: 1.0,
                radius_top: 0.0,
                depth: 2.0,
                cap: CircleFill::Ngon,
            },
            "PRIM_CONE_NGON",
        ),
    ];
    for (primitive, name) in cases {
        assert_exact(&added(primitive), &oracle(FILE, name), name);
    }
}

#[test]
fn spheres_match_blender_geometry() {
    let cases = [
        (
            Primitive::UvSphere {
                segments: 5,
                rings: 4,
                radius: 1.0,
            },
            "PRIM_UVSPHERE",
        ),
        (
            Primitive::IcoSphere {
                subdivisions: 2,
                radius: 1.0,
            },
            "PRIM_ICO2",
        ),
    ];
    for (primitive, name) in cases {
        let expected: Expected = oracle(FILE, name);
        let mesh = added(primitive);
        assert_eq!(mesh.point_count(), expected.verts.len());
        assert_eq!(unmatched_corners(&mesh, &expected), 0, "{name}");
    }
}

#[test]
fn primitive_rejects_bad_parameters() {
    let mut mesh = EditMesh::new();
    assert!(
        mesh.add_primitive(
            &Primitive::Circle {
                vertices: 2,
                radius: 1.0,
                fill: CircleFill::Ngon
            },
            Mat4::IDENTITY,
            false
        )
        .is_err()
    );
    assert_eq!(mesh.vert_count(), 0);
}
