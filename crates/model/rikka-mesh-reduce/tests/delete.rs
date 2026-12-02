use rikka_mesh_edit::SelectMode;
use rikka_mesh_reduce::{
    DeleteEdgeLoopOptions, DeleteOptions, DeleteType, delete, delete_edge_loop,
};

use crate::support::{Mesh, Outcome, Pick, assert_outcome, edit_mesh, oracle, select};

const FILE: &str = "delete_dissolve";

#[test]
fn delete_types_match_blender() {
    let cases: [(DeleteType, &[u32], &str); 3] = [
        (DeleteType::Verts, &[6, 7, 12], "DELETE_VERT"),
        (DeleteType::Faces, &[6, 7, 11, 12], "DELETE_FACE"),
        (
            DeleteType::OnlyFaces,
            &[6, 7, 8, 11, 12, 13],
            "DELETE_ONLY_FACE",
        ),
    ];
    let grid: Mesh = oracle(FILE, "GRID");
    for (kind, verts, name) in cases {
        let mut mesh = edit_mesh(&grid, SelectMode::VERT);
        select(
            &mut mesh,
            Pick {
                verts,
                ..Pick::default()
            },
        );
        delete(&mut mesh, &DeleteOptions { kind }).expect("operator runs");
        assert_outcome(&mesh, &oracle::<Outcome>(FILE, name));
    }
}

#[test]
fn delete_edge_loop_matches_blender() {
    let grid: Mesh = oracle(FILE, "GRID");
    let mut mesh = edit_mesh(&grid, SelectMode::EDGE);
    select(
        &mut mesh,
        Pick {
            edges: &[5, 16, 25],
            ..Pick::default()
        },
    );
    delete_edge_loop(
        &mut mesh,
        &DeleteEdgeLoopOptions {
            use_face_split: true,
        },
    )
    .expect("operator runs");
    assert_outcome(&mesh, &oracle::<Outcome>(FILE, "DELETE_EDGE_LOOP_SPLIT"));
}
