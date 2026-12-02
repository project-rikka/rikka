use rikka_mesh_modifiers::{BoundaryShape, Solidify, SolidifyMode, ThicknessMode};

use crate::compare::{MeshData, assert_mesh, assert_order};
use crate::support::{
    Oracle, Scene, assert_edges, assert_matches, cylinder, grid, oracle, run, run_in,
};

const GROUPS: &[&str] = &["Shell", "Rim", "Weight"];

fn complex(thickness: f32) -> Solidify {
    Solidify {
        solidify_mode: SolidifyMode::Complex,
        thickness,
        ..Solidify::default()
    }
}

#[test]
fn complex_solidify_matches_blender() {
    let cases: [(&str, &[&str], Solidify, &str); 5] = [
        ("GRID_INPUT", &[], complex(0.1), "COMPLEX_GRID"),
        (
            "GRID_GROUPS_INPUT",
            GROUPS,
            Solidify {
                offset: 0.0,
                nonmanifold_thickness_mode: ThicknessMode::Fixed,
                nonmanifold_boundary_mode: BoundaryShape::Round,
                material_offset: 1,
                material_offset_rim: 2,
                shell_vertex_group: String::from("Shell"),
                rim_vertex_group: String::from("Rim"),
                ..complex(0.2)
            },
            "COMPLEX_GRID_ROUND",
        ),
        (
            "TEE_INPUT",
            &[],
            Solidify {
                nonmanifold_thickness_mode: ThicknessMode::Fixed,
                use_rim_only: true,
                ..complex(0.1)
            },
            "COMPLEX_TEE_RIM_ONLY",
        ),
        ("MOBIUS_INPUT", &[], complex(0.05), "COMPLEX_MOBIUS"),
        ("CROSS_INPUT", &[], complex(0.1), "COMPLEX_CROSS"),
    ];
    for (input, groups, solidify, expected) in cases {
        let scene = Scene {
            materials: match groups.is_empty() {
                true => 0,
                false => 3,
            },
            ..Scene::default()
        };
        let input: MeshData = oracle("solidify", input);
        let expected: MeshData = oracle("solidify", expected);
        let evaluated = run_in(&input.build(groups), solidify, &scene).mesh;
        assert_mesh(&evaluated, &expected);
        assert_order(&evaluated, &expected);
    }
}

#[test]
fn simple_solidify_matches_blender() {
    let cases: [(Solidify, bool, &str); 2] = [
        (
            Solidify {
                thickness: 0.1,
                ..Solidify::default()
            },
            false,
            "SOLIDIFY_GRID",
        ),
        (
            Solidify {
                thickness: 0.8,
                thickness_clamp: 0.5,
                use_thickness_angle_clamp: true,
                ..Solidify::default()
            },
            true,
            "SOLIDIFY_CYLINDER_CLAMP",
        ),
    ];
    for (solidify, on_cylinder, name) in cases {
        let source = match on_cylinder {
            true => cylinder(),
            false => grid(),
        };
        let expected: Oracle = oracle("basic", name);
        let evaluated = run(&source, solidify).mesh;
        assert_matches(&evaluated, &expected);
        assert_edges(&evaluated, &expected);
    }
}
