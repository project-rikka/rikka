use glam::Mat4;
use rikka_mesh_modifiers::{
    Boolean, BooleanOperand, BooleanOperation, BooleanSolver, CollectionRef, Modifier, NoteKind,
    ObjectRef, Purpose, SkipReason, evaluate,
};
use rikka_polymesh::Polymesh;

use crate::compare::{MeshData, assert_mesh};
use crate::support::{Scene, oracle, run_in};

const FILE: &str = "boolean";
const CUTTER: ObjectRef = ObjectRef::new(0);
const CUTTERS: CollectionRef = CollectionRef::new(0);

fn matrix(name: &str) -> Mat4 {
    Mat4::from_cols_array(&oracle::<[f32; 16]>(FILE, name))
}

fn target() -> Polymesh {
    oracle::<MeshData>(FILE, "BOOLEAN_CUBE").build(&[])
}

fn cube_without_uvs() -> Polymesh {
    let mut mesh = target();
    mesh.attributes.remove("UVMap");
    mesh.uv_maps = Default::default();
    mesh
}

fn scene() -> Scene {
    Scene {
        matrix: matrix("TARGET_MATRIX"),
        ..Scene::default()
    }
    .with_object(matrix("CUTTER_MATRIX"), Some(target()))
    .with_object(matrix("OTHER_MATRIX"), Some(cube_without_uvs()))
    .with_object(matrix("PLAIN_MATRIX"), Some(cube_without_uvs()))
}

fn collection_scene() -> Scene {
    Scene {
        collections: vec![
            vec![ObjectRef::new(0), ObjectRef::new(1)],
            vec![ObjectRef::new(0), ObjectRef::new(2)],
        ],
        ..scene()
    }
}

fn object(operation: BooleanOperation, solver: BooleanSolver) -> Boolean {
    Boolean {
        operation,
        solver,
        object: Some(CUTTER),
        ..Boolean::default()
    }
}

fn assert_summary(mesh: &Polymesh, name: &str) {
    let summary: Vec<(String, usize, usize, usize, f32)> = oracle(FILE, "BOOLEAN_SUMMARY");
    let &(_, points, edges, faces, volume) = summary
        .iter()
        .find(|entry| entry.0 == name)
        .expect("summary exists");
    assert_eq!(
        (mesh.point_count(), mesh.edge_count(), mesh.face_count()),
        (points, edges, faces),
        "{name} counts"
    );
    let mut measured = 0.0;
    for face in 0..mesh.face_count() {
        let corners = mesh.face_verts(face);
        let first = mesh.positions[corners[0] as usize];
        for pair in corners[1..].windows(2) {
            let b = mesh.positions[pair[0] as usize];
            let c = mesh.positions[pair[1] as usize];
            measured += first.dot(b.cross(c)) / 6.0;
        }
    }
    assert!(
        (measured - volume).abs() < 1.0e-4,
        "{name} volume {measured} != {volume}"
    );
}

#[test]
fn boolean_matches_blender() {
    let cases: [(Boolean, &str, bool); 2] = [
        (
            object(BooleanOperation::Difference, BooleanSolver::Exact),
            "BOOLEAN_DIFFERENCE_EXACT",
            false,
        ),
        (
            Boolean {
                operand_type: BooleanOperand::Collection,
                collection: Some(CUTTERS),
                ..object(BooleanOperation::Union, BooleanSolver::Exact)
            },
            "BOOLEAN_COLLECTION_UNION",
            true,
        ),
    ];
    for (boolean, name, collection) in cases {
        let scene = match collection {
            true => collection_scene(),
            false => scene(),
        };
        let evaluated = run_in(&target(), boolean, &scene);
        assert_summary(&evaluated.mesh, name);
        assert_mesh(&evaluated.mesh, &oracle(FILE, name));
    }
}

#[test]
fn boolean_reports_blender_errors() {
    let cases: [(Boolean, Scene, SkipReason); 3] = [
        (
            Boolean {
                operand_type: BooleanOperand::Collection,
                collection: Some(CUTTERS),
                ..object(BooleanOperation::Intersect, BooleanSolver::Fast)
            },
            collection_scene(),
            SkipReason::IntersectNeedsExact,
        ),
        (
            Boolean {
                operand_type: BooleanOperand::Collection,
                collection: Some(CUTTERS),
                ..object(BooleanOperation::Union, BooleanSolver::Fast)
            },
            Scene {
                collections: vec![Vec::new()],
                ..scene()
            },
            SkipReason::EmptyCollection,
        ),
        (
            Boolean {
                operand_type: BooleanOperand::Collection,
                ..object(BooleanOperation::Union, BooleanSolver::Fast)
            },
            scene(),
            SkipReason::MissingObject,
        ),
    ];
    let mesh = target();
    for (boolean, scene, reason) in cases {
        let stack = [Modifier::new("Boolean", boolean)];
        let evaluated = evaluate(&mesh, &stack, &scene, Purpose::Viewport);
        assert_eq!(evaluated.mesh.positions, mesh.positions);
        assert_eq!(
            evaluated
                .notes
                .iter()
                .map(|note| &note.kind)
                .collect::<Vec<_>>(),
            [&NoteKind::Skipped(reason)]
        );
    }
}
