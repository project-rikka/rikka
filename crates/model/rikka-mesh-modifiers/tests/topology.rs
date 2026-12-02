use glam::Vec3;
use rikka_mesh_modifiers::{Array, Triangulate, Weld};
use rikka_polymesh::QuadMethod;

use crate::support::{Oracle, assert_edges, assert_matches, build, cube, cylinder, oracle, run};

const FILE: &str = "basic";

#[test]
fn array_merges_neighbouring_copies() {
    let array = Array {
        count: 3,
        use_merge_vertices: true,
        ..Array::default()
    };
    assert_matches(&run(&cube(), array).mesh, &oracle(FILE, "ARRAY_MERGE"));
}

#[test]
fn weld_merges_close_points() {
    let points = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
        [1.0004, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [2.0, 1.0, 0.0],
        [1.0004, 1.0, 0.0],
    ];
    let mesh = build(
        points.iter().copied().map(Vec3::from).collect(),
        &[
            [0, 3],
            [0, 1],
            [1, 2],
            [2, 3],
            [4, 7],
            [4, 5],
            [5, 6],
            [6, 7],
        ],
        &[&[0, 1, 2, 3], &[4, 5, 6, 7]],
    );
    let weld = Weld {
        merge_threshold: 0.001,
        ..Weld::default()
    };
    let evaluated = run(&mesh, weld).mesh;
    let expected: Oracle = oracle(FILE, "WELD_ALL");
    assert_matches(&evaluated, &expected);
    assert_edges(&evaluated, &expected);
}

#[test]
fn triangulate_matches_blender() {
    let triangulate = Triangulate {
        quad_method: QuadMethod::Beauty,
        ..Triangulate::default()
    };
    let evaluated = run(&cylinder(), triangulate).mesh;
    let expected: Oracle = oracle(FILE, "TRIANGULATE_BEAUTY");
    assert_matches(&evaluated, &expected);
    assert_edges(&evaluated, &expected);
}
