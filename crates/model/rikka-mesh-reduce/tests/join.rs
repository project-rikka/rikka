use std::f32::consts::PI;

use rikka_mesh_edit::{EditMesh, SelectMode};
use rikka_mesh_reduce::{JoinTrianglesOptions, join_triangles};

use crate::support::{Mesh, Outcome, Pick, assert_outcome, edit_mesh, oracle, select};

const FILE: &str = "reduce";

fn all_faces(mesh: &mut EditMesh) {
    let faces: Vec<u32> = (0..mesh.face_count() as u32).collect();
    select(
        mesh,
        Pick {
            faces: &faces,
            ..Pick::default()
        },
    );
}

#[test]
fn join_triangles_matches_blender() {
    let cases: [(JoinTrianglesOptions, &str); 2] = [
        (JoinTrianglesOptions::default(), "JOIN"),
        (
            JoinTrianglesOptions {
                topology_influence: 1.5,
                face_threshold: Some(60.0f32.to_radians()),
                shape_threshold: Some(70.0f32.to_radians()),
                ..JoinTrianglesOptions::default()
            },
            "JOIN_TOPOLOGY",
        ),
    ];
    let fixture: Mesh = oracle(FILE, "JOIN_FIXTURE");
    for (options, name) in cases {
        let mut mesh = edit_mesh(&fixture, SelectMode::FACE);
        all_faces(&mut mesh);
        join_triangles(&mut mesh, &options).expect("operator runs");
        assert_outcome(&mesh, &oracle::<Outcome>(FILE, name));
    }
}

#[test]
fn join_triangles_compares_attributes() {
    let fixture: Mesh = oracle(FILE, "JOIN_MIXED");
    let mut mesh = edit_mesh(&fixture, SelectMode::FACE);
    let faces: Vec<_> = mesh.faces().collect();
    for (index, face) in faces.into_iter().enumerate() {
        if index % 5 == 0 {
            mesh.set_face_material(face, 1);
        }
    }
    let edges: Vec<_> = mesh.edges().collect();
    for (index, edge) in edges.into_iter().enumerate() {
        if index % 4 == 0 {
            mesh.set_edge_seam(edge, true);
        }
        if index % 6 == 1 {
            mesh.set_edge_sharp(edge, true);
        }
    }
    all_faces(&mut mesh);
    join_triangles(
        &mut mesh,
        &JoinTrianglesOptions {
            face_threshold: Some(PI),
            shape_threshold: Some(PI),
            uvs: true,
            seam: true,
            sharp: true,
            materials: true,
            ..JoinTrianglesOptions::default()
        },
    )
    .expect("operator runs");
    assert_outcome(&mesh, &oracle::<Outcome>(FILE, "JOIN_COMPARE"));
}
