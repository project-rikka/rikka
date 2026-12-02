use rikka_mesh_modifiers::{
    Decimate, DecimateType, Modifier, NoteKind, Purpose, SkipReason, evaluate,
};
use rikka_polymesh::Polymesh;

use crate::compare::{MeshData, assert_mesh};
use crate::support::{Scene, grid, oracle};

const FILE: &str = "decimate";

fn decimated(mesh: &Polymesh, decimate: Decimate, scene: &Scene) -> (Polymesh, Vec<NoteKind>) {
    let stack = [Modifier::new("Decimate", decimate)];
    let evaluated = evaluate(mesh, &stack, scene, Purpose::Viewport);
    (
        evaluated.mesh,
        evaluated.notes.into_iter().map(|note| note.kind).collect(),
    )
}

#[test]
fn decimate_matches_blender() {
    let cases: [(&str, &[&str], Decimate, &str); 3] = [
        (
            "BUMPY_INPUT",
            &[],
            Decimate {
                ratio: 0.35,
                ..Decimate::default()
            },
            "DECIMATE_COLLAPSE",
        ),
        (
            "BUMPY_GROUP_INPUT",
            &["Keep"],
            Decimate {
                ratio: 0.4,
                vertex_group: String::from("Keep"),
                vertex_group_factor: 3.0,
                invert_vertex_group: true,
                ..Decimate::default()
            },
            "DECIMATE_GROUP",
        ),
        (
            "BOX_INPUT",
            &[],
            Decimate {
                decimate_type: DecimateType::Planar,
                ..Decimate::default()
            },
            "DECIMATE_PLANAR",
        ),
    ];
    let scene = Scene {
        materials: 2,
        ..Scene::default()
    };
    let counts: Vec<(String, u32)> = oracle(FILE, "DECIMATE_FACE_COUNTS");
    for (input, groups, decimate, name) in cases {
        let input: MeshData = oracle(FILE, input);
        let expected: MeshData = oracle(FILE, name);
        let (mesh, notes) = decimated(&input.build(groups), decimate, &scene);
        assert_mesh(&mesh, &expected);
        let &(_, count) = counts
            .iter()
            .find(|entry| entry.0 == name)
            .expect("face count exists");
        assert_eq!(notes, [NoteKind::FaceCount(count)], "{name}");
    }
}

#[test]
fn decimate_needs_more_than_three_faces() {
    let mut mesh = grid();
    mesh.face_offsets.truncate(4);
    mesh.corner_verts.truncate(12);
    mesh.corner_edges.truncate(12);
    let (result, notes) = decimated(
        &mesh,
        Decimate {
            ratio: 0.5,
            ..Decimate::default()
        },
        &Scene::default(),
    );
    assert_eq!(result.face_count(), 3);
    assert_eq!(
        notes,
        [
            NoteKind::FaceCount(3),
            NoteKind::Skipped(SkipReason::TooFewFaces)
        ]
    );
}
