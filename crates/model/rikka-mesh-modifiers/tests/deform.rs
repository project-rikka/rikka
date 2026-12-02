use glam::{Mat4, Vec3};
use rikka_mesh_modifiers::{
    Context, CorrectiveSmooth, Lattice, LatticeGrid, LatticeInterpolation, WeightedNormal,
};
use rikka_polymesh::Polymesh;

use crate::compare::NORMAL_TOLERANCE;
use crate::support::{Fixture, assert_close, oracle, run, run_in};

const FILE: &str = "deform";
const DEFORM_TOLERANCE: f32 = 2.0e-5;

struct Rest {
    positions: Vec<Vec3>,
}

impl Context for Rest {
    fn object_matrix(&self) -> Mat4 {
        Mat4::IDENTITY
    }

    fn original_positions(&self) -> Option<&[Vec3]> {
        Some(&self.positions)
    }

    fn material_count(&self) -> usize {
        0
    }
}

fn assert_near(actual: &[Vec3], expected: &[[f32; 3]], tolerance: f32) {
    assert_eq!(actual.len(), expected.len(), "count");
    for (index, (actual, expected)) in actual.iter().zip(expected).enumerate() {
        let expected = Vec3::from(*expected);
        assert!(
            actual.abs_diff_eq(expected, tolerance),
            "element {index}: {actual} != {expected}"
        );
    }
}

#[test]
fn weighted_normal_matches_blender() {
    let cases: [(WeightedNormal, &str); 2] = [
        (WeightedNormal::default(), "WEIGHTED_FACE_AREA"),
        (
            WeightedNormal {
                weight: 90,
                keep_sharp: true,
                vertex_group: "Group".to_owned(),
                ..WeightedNormal::default()
            },
            "WEIGHTED_GROUP_KEEP",
        ),
    ];
    let members: Vec<u32> = oracle(FILE, "WEIGHTED_GROUP");
    for (settings, name) in cases {
        let mut mesh = oracle::<Fixture>(FILE, "WEIGHTED_MESH").build();
        let group = mesh.vertex_groups.add("Group");
        mesh.vertex_groups.ensure_weights(mesh.point_count());
        for &point in &members {
            mesh.vertex_groups.set_weight(point as usize, group, 0.5);
        }
        let evaluated = run(&mesh, settings);
        let normals = evaluated.mesh.custom_normals().expect("custom normals");
        let expected: Vec<[f32; 3]> = oracle(FILE, name);
        assert_near(normals, &expected, 2.0 * NORMAL_TOLERANCE);
    }
}

fn bent() -> (Polymesh, Rest) {
    let mut mesh = oracle::<Fixture>(FILE, "SMOOTH_MESH").build();
    let rest = Rest {
        positions: mesh.positions.clone(),
    };
    let bent: Vec<[f32; 3]> = oracle(FILE, "SMOOTH_BENT");
    mesh.positions = bent.into_iter().map(Vec3::from).collect();
    let group = mesh.vertex_groups.add("Top");
    mesh.vertex_groups.ensure_weights(mesh.point_count());
    let weights: Vec<f32> = oracle(FILE, "SMOOTH_WEIGHTS");
    for (point, &weight) in weights.iter().enumerate() {
        mesh.vertex_groups.set_weight(point, group, weight);
    }
    (mesh, rest)
}

#[test]
fn corrective_smooth_matches_blender() {
    let cases: [(CorrectiveSmooth, &str); 2] = [
        (CorrectiveSmooth::default(), "SMOOTH_SIMPLE"),
        (
            CorrectiveSmooth {
                iterations: 3,
                use_only_smooth: true,
                ..CorrectiveSmooth::default()
            },
            "SMOOTH_ONLY",
        ),
    ];
    for (settings, name) in cases {
        let (mesh, rest) = bent();
        let evaluated = run_in(&mesh, settings, &rest);
        let expected: Vec<[f32; 3]> = oracle(FILE, name);
        assert_near(&evaluated.mesh.positions, &expected, DEFORM_TOLERANCE);
    }
}

fn lattice_grid(interpolation: [LatticeInterpolation; 3]) -> LatticeGrid {
    let world: [f32; 16] = oracle(FILE, "LATTICE_WORLD");
    let mesh_world: [f32; 16] = oracle(FILE, "LATTICE_MESH_WORLD");
    let transform = Mat4::from_cols_array(&mesh_world).inverse() * Mat4::from_cols_array(&world);
    let mut grid = LatticeGrid::new([3, 2, 4], transform);
    let rest: Vec<Vec3> = (0..grid.point_count())
        .map(|index| grid.rest_point(grid.cell(index)))
        .collect();
    assert_close(&rest, &oracle::<Vec<[f32; 3]>>(FILE, "LATTICE_REST"));
    let points: Vec<[f32; 3]> = oracle(FILE, "LATTICE_POINTS");
    grid.points_mut()
        .iter_mut()
        .zip(points)
        .for_each(|(point, expected)| *point = Vec3::from(expected));
    grid.interpolation = interpolation;
    grid
}

#[test]
fn lattice_matches_blender() {
    use LatticeInterpolation::{BSpline, CatmullRom, Linear};
    let cases: [(Lattice, &str); 2] = [
        (
            Lattice {
                lattice: lattice_grid([BSpline, Linear, CatmullRom]),
                ..Lattice::default()
            },
            "LATTICE_MIXED",
        ),
        (
            Lattice {
                lattice: lattice_grid([BSpline; 3]),
                strength: 0.7,
                vertex_group: "Mask".to_owned(),
                ..Lattice::default()
            },
            "LATTICE_GROUP",
        ),
    ];
    let mask: Vec<f32> = oracle(FILE, "LATTICE_MASK");
    for (settings, name) in cases {
        let mut mesh = oracle::<Fixture>(FILE, "LATTICE_MESH").build();
        let group = mesh.vertex_groups.add("Mask");
        mesh.vertex_groups.ensure_weights(mesh.point_count());
        for (point, &weight) in mask.iter().enumerate() {
            mesh.vertex_groups.set_weight(point, group, weight);
        }
        let evaluated = run(&mesh, settings);
        let expected: Vec<[f32; 3]> = oracle(FILE, name);
        assert_near(&evaluated.mesh.positions, &expected, DEFORM_TOLERANCE);
    }
}
