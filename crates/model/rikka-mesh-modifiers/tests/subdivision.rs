use rikka_mesh_modifiers::{
    BoundarySmooth, Modifier, Purpose, StackCache, Subdivision, SubdivisionType, UvSmooth,
    evaluate, evaluate_cached,
};
use rikka_polymesh::Polymesh;

use crate::compare::{MeshData, assert_order};
use crate::support::{
    Oracle, Scene, assert_edges, assert_matches, assert_uvs, cube, grid, oracle, run, with_uvs,
};

#[test]
fn subdivision_matches_blender() {
    let cases: [(bool, Subdivision, &str); 4] = [
        (false, Subdivision::default(), "SUBSURF_CUBE_1"),
        (
            false,
            Subdivision {
                subdivision_type: SubdivisionType::Simple,
                ..Subdivision::default()
            },
            "SUBSURF_SIMPLE",
        ),
        (
            true,
            Subdivision {
                boundary_smooth: BoundarySmooth::PreserveCorners,
                ..Subdivision::default()
            },
            "SUBSURF_GRID_BOUNDARY_CORNERS",
        ),
        (
            true,
            Subdivision {
                uv_smooth: UvSmooth::All,
                ..Subdivision::default()
            },
            "SUBSURF_GRID_UV_ALL",
        ),
    ];
    for (on_grid, subdivision, name) in cases {
        let expected: Oracle = oracle("basic", name);
        let source = match (on_grid, expected.uvs.is_empty()) {
            (false, _) => cube(),
            (true, true) => grid(),
            (true, false) => with_uvs(grid()),
        };
        let evaluated = run(&source, subdivision).mesh;
        assert_matches(&evaluated, &expected);
        assert_edges(&evaluated, &expected);
        if !expected.uvs.is_empty() {
            assert_uvs(&evaluated, "UVMap", &expected.uvs);
        }
    }
}

#[test]
fn deep_subdivision_follows_blender_element_order() {
    let input: MeshData = oracle("subsurf", "SUBSURF_NGON_INPUT");
    let subdivision = Subdivision {
        levels: 2,
        use_limit_surface: false,
        ..Subdivision::default()
    };
    let evaluated = run(&input.build(&[]), subdivision).mesh;
    assert_order(&evaluated, &oracle("subsurf", "SUBSURF_NGON_2"));
}

#[test]
fn cached_evaluation_matches_fresh_evaluation() {
    let stack = [Modifier::new(
        "Subdivision",
        Subdivision {
            levels: 2,
            ..Subdivision::default()
        },
    )];
    let scene = Scene::default();
    let mut cache = StackCache::new();
    let mut source = with_uvs(grid());
    let moved = |mut mesh: Polymesh, offset: f32| {
        for position in mesh.positions.iter_mut().step_by(3) {
            position.z += offset;
        }
        mesh
    };
    let mut extra = source.clone();
    extra.retain_faces(&[false]);
    for step in 0..4 {
        source = match step {
            2 => extra.clone(),
            _ => moved(source, 0.25),
        };
        let cached = evaluate_cached(&source, &stack, &scene, Purpose::Viewport, &mut cache);
        let fresh = evaluate(&source, &stack, &scene, Purpose::Viewport);
        assert_eq!(cached, fresh, "step {step}");
    }
}
