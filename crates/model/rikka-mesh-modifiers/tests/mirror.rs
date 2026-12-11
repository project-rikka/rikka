use glam::Vec3;
use rikka_mesh_modifiers::Mirror;

use crate::support::{
    Oracle, assert_edges, assert_matches, assert_uvs, cube, grid, moved, oracle, run,
    with_side_groups, with_uvs,
};

const FILE: &str = "basic";

#[test]
fn mirror_merges_and_flips_uvs_and_groups() {
    let expected: Oracle = oracle(FILE, "MIRROR_MERGE_UV_GROUPS");
    let source = with_side_groups(with_uvs(grid()));
    let mirror = Mirror {
        use_mirror_u: true,
        mirror_offset: glam::Vec2::new(0.25, 0.0),
        offset: glam::Vec2::new(0.0, 0.5),
        ..Mirror::default()
    };
    let evaluated = run(&source, mirror).mesh;
    assert_matches(&evaluated, &expected);
    assert_uvs(&evaluated, "UVMap", &expected.uvs);
    for (point, expected) in expected.groups.iter().enumerate() {
        for &(group, weight) in expected {
            let actual = evaluated.vertex_groups.weight(point, group);
            assert!(
                (actual - weight).abs() < 1.0e-5,
                "point {point} group {group}: {actual} != {weight}"
            );
        }
        assert_eq!(
            evaluated.vertex_groups.weights.row(point).len(),
            expected.len(),
            "point {point}"
        );
    }
}

#[test]
fn mirror_bisects_and_mirrors_two_axes() {
    let expected: Oracle = oracle(FILE, "MIRROR_BISECT_YZ");
    let source = moved(cube(), Vec3::new(0.3, 0.25, 0.5), Vec3::ONE);
    let mirror = Mirror {
        use_axis: [false, true, true],
        use_bisect_axis: [false, true, false],
        use_bisect_flip_axis: [false, true, false],
        ..Mirror::default()
    };
    let evaluated = run(&source, mirror).mesh;
    assert_matches(&evaluated, &expected);
    assert_edges(&evaluated, &expected);
}
