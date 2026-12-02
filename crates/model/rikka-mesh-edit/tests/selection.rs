use glam::{Mat4, Vec3};
use rikka_mesh_edit::{
    EditMesh, Element, FaceId, PathOptions, SelectMode, SimilarFace, SimilarRegions, SimilarValue,
    WalkDelimit,
};
use rikka_polymesh::Polymesh;
use serde::Deserialize;

use crate::support::{
    Selected, assert_selected, build, checked, edge, face, grid, oracle, pick, vert,
};

const FILE: &str = "selection";

fn grid65(mode: SelectMode) -> EditMesh {
    let mut mesh = grid(6, 5);
    mesh.set_select_mode(mode);
    mesh
}

fn edges(mesh: &EditMesh, pairs: &[[u32; 2]]) -> Vec<Element> {
    pairs
        .iter()
        .map(|&[a, b]| Element::Edge(edge(mesh, a, b)))
        .collect()
}

fn verts(ids: &[u32]) -> Vec<Element> {
    ids.iter()
        .map(|&index| Element::Vert(vert(index)))
        .collect()
}

fn faces(ids: &[u32]) -> Vec<Element> {
    ids.iter()
        .map(|&index| Element::Face(face(index)))
        .collect()
}

#[test]
fn edge_loops_and_rings_match_blender() {
    let cases: [(bool, &str); 2] = [(false, "LOOP_INTERIOR"), (true, "RING")];
    for (ring, name) in cases {
        let mut mesh = grid65(SelectMode::EDGE);
        let chosen = edges(&mesh, &[[8, 15]]);
        pick(&mut mesh, &chosen);
        match ring {
            false => {
                mesh.select_edge_loops(WalkDelimit::LOOP_OUTER_CORNERS | WalkDelimit::LOOP_NGONS)
            }
            true => mesh.select_edge_rings(WalkDelimit::RING_NGONS),
        };
        assert_selected(&mesh, &oracle::<Selected>(FILE, name));
    }
}

#[test]
fn more_and_less_match_blender() {
    let cases: [(Vec<Element>, bool, &str); 2] = [
        (faces(&[14]), true, "MORE_FACE"),
        (
            faces(&[7, 8, 9, 13, 14, 15, 19, 20, 21]),
            false,
            "LESS_FACE",
        ),
    ];
    for (chosen, more, name) in cases {
        let mut mesh = grid65(SelectMode::FACE);
        pick(&mut mesh, &chosen);
        match more {
            true => mesh.select_more(false),
            false => mesh.select_less(true),
        }
        assert_selected(&mesh, &oracle::<Selected>(FILE, name));
    }
}

#[test]
fn shortest_paths_match_blender() {
    let cases: [(SelectMode, Vec<Element>, bool, &str); 2] = [
        (SelectMode::VERT, verts(&[0, 33]), false, "PATH_VERT"),
        (SelectMode::FACE, faces(&[7, 22]), true, "PATH_FACE_FILL"),
    ];
    for (mode, chosen, fill, name) in cases {
        let mut mesh = grid65(mode);
        pick(&mut mesh, &chosen);
        let options = PathOptions {
            fill,
            ..PathOptions::default()
        };
        assert!(mesh.select_shortest_path(chosen[0], &options));
        assert_selected(&mesh, &oracle::<Selected>(FILE, name));
    }
}

#[test]
fn region_conversions_match_blender() {
    let mut mesh = grid65(SelectMode::EDGE);
    let ring = edges(
        &mesh,
        &[
            [8, 9],
            [9, 10],
            [10, 17],
            [17, 24],
            [24, 23],
            [23, 22],
            [22, 15],
            [15, 8],
        ],
    );
    pick(&mut mesh, &ring);
    mesh.select_loop_inner_region(false);
    assert_selected(&mesh, &oracle::<Selected>(FILE, "LOOP_TO_REGION"));

    let mut mesh = grid65(SelectMode::FACE);
    pick(&mut mesh, &faces(&[7, 8, 13, 14]));
    mesh.select_region_boundary();
    assert_selected(&mesh, &oracle::<Selected>(FILE, "REGION_TO_LOOP"));
}

#[derive(Deserialize)]
struct RegionCase {
    positions: Vec<[i32; 2]>,
    edges: Vec<[u32; 2]>,
    faces: Vec<Vec<u32>>,
    corner_edges: Vec<u32>,
    picked: Vec<u32>,
    selected: Vec<u32>,
}

fn region_mesh(case: &RegionCase) -> EditMesh {
    let mut offsets = vec![0u32];
    let mut corners = Vec::new();
    for face in &case.faces {
        corners.extend_from_slice(face);
        offsets.push(corners.len() as u32);
    }
    let polymesh = Polymesh {
        positions: case
            .positions
            .iter()
            .map(|&[x, y]| Vec3::new(x as f32, y as f32, 0.0))
            .collect(),
        edges: case.edges.clone(),
        face_offsets: offsets,
        corner_verts: corners,
        corner_edges: case.corner_edges.clone(),
        ..Polymesh::default()
    };
    let mut mesh = EditMesh::from_polymesh(&polymesh).expect("region fixture");
    mesh.set_select_mode(SelectMode::FACE);
    for &index in &case.picked {
        mesh.select_face(face(index), true);
    }
    mesh
}

#[test]
fn similar_region_matches_blender() {
    for name in ["REGION_BLOCK", "REGION_TRIANGLES"] {
        let case: RegionCase = oracle(FILE, name);
        let mut mesh = region_mesh(&case);
        assert!(matches!(
            mesh.select_similar_region(),
            SimilarRegions::Found(_)
        ));
        checked(&mesh);
        let selected: Vec<u32> = mesh
            .faces()
            .filter(|&face| mesh.is_face_selected(face))
            .map(FaceId::raw)
            .collect();
        assert_eq!(selected, case.selected, "{name}");
    }
}

#[test]
fn similar_faces_compare_in_world_space() {
    let mut reference = build(
        &[
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
        ],
        &[&[0, 1, 2, 3]],
        &[],
    );
    reference.select_face(face(0), true);
    let scale = Mat4::from_scale(Vec3::splat(2.0));
    let values = reference.selected_similar_face_values(SimilarFace::Area, &scale);
    assert_eq!(values, [SimilarValue::Scalar(4.0)]);
    let mut target = build(
        &[
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [3.0, 0.0, 0.0],
            [5.0, 0.0, 0.0],
            [5.0, 2.0, 0.0],
            [3.0, 2.0, 0.0],
        ],
        &[&[0, 1, 2, 3], &[4, 5, 6, 7]],
        &[],
    );
    target.set_select_mode(SelectMode::FACE);
    let changed = target.select_similar_faces_matching(
        SimilarFace::Area,
        rikka_mesh_edit::Compare::Equal,
        0.0,
        &values,
        &Mat4::IDENTITY,
    );
    assert!(changed);
    assert!(!target.is_face_selected(face(0)));
    assert!(target.is_face_selected(face(1)));
}
