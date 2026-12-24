use glam::Vec3;
use rikka_mesh_build::{
    Axis, Falloff, Pin, Smoothing, deform_rigidly, falloff_weights, smooth, spread_values,
    symmetrize,
};
use rikka_polymesh::{Influence, Polymesh};

use crate::support::{assert_sound, grid};

#[test]
fn both_sides_match_after_symmetrizing_a_mesh_that_crosses_the_middle() {
    let mut mesh = grid(5, 2);
    for (index, position) in mesh.positions.iter_mut().enumerate() {
        position.x -= 1.3;
        position.y = (index % 3) as f32 * 0.1;
    }
    let half = symmetrize(&mesh, Axis::X, true, 1e-4, &|_| None).expect("a mirror image");
    assert_sound(&half);
    for position in &half.positions {
        let opposite = Axis::X.mirror(*position);
        assert!(
            half.positions
                .iter()
                .any(|other| other.distance(opposite) < 1e-5)
        );
    }
}

#[test]
fn points_on_the_middle_hang_on_both_sides_alike() {
    let mut mesh = grid(2, 1);
    for position in &mut mesh.positions {
        position.x -= 1.0;
    }
    let (left, right) = (
        mesh.vertex_groups.add("left"),
        mesh.vertex_groups.add("right"),
    );
    mesh.vertex_groups.ensure_weights(mesh.positions.len());
    mesh.vertex_groups.weights.edit_rows(|_, row| {
        *row = [(left, 0.7), (right, 0.3)]
            .map(|(group, weight)| Influence { group, weight })
            .to_vec();
    });
    let partner = |name: &str| match name {
        "left" => Some("right".to_owned()),
        _ => Some("left".to_owned()),
    };
    let whole = symmetrize(&mesh, Axis::X, true, 1e-4, &partner).expect("a mirror image");
    assert_sound(&whole);
    for (point, at) in whole.positions.iter().enumerate() {
        let expected = [0.3, 0.5, 0.7][(at.x + 1.0) as usize];
        let weight = whole.vertex_groups.weight(point, left);
        assert!((weight - expected).abs() < 1e-5, "{at}: {weight}");
    }
}

#[test]
fn pinned_points_arrive_and_edges_keep_their_length() {
    let mut mesh = grid(10, 2);
    let before = mesh.clone();
    let pins: Vec<Pin> = before
        .positions
        .iter()
        .enumerate()
        .filter(|(_, at)| at.x == 0.0 || at.x == 10.0)
        .map(|(point, at)| Pin {
            point: point as u32,
            target: match at.x == 0.0 {
                true => *at,
                false => Vec3::new(8.0, 4.0, at.z),
            },
            strength: 1.0,
        })
        .collect();
    deform_rigidly(&mut mesh, &pins).expect("it settles");
    for pin in &pins {
        assert!(mesh.positions[pin.point as usize].distance(pin.target) < 0.1);
    }
    for &[a, b] in &mesh.edges {
        let length = mesh.positions[a as usize].distance(mesh.positions[b as usize]);
        assert!((0.7..1.3).contains(&length), "an edge became {length}");
    }
}

#[test]
fn smoothing_flattens_a_bump_and_leaves_the_rest() {
    let mut mesh = grid(6, 6);
    let bump = 24;
    mesh.positions[bump].y = 1.0;
    let mut marked = vec![false; mesh.point_count()];
    marked[bump] = true;
    let weights = falloff_weights(&mesh, &marked, 1.5, Falloff::Smooth);
    let untouched = mesh.positions[0];
    smooth(
        &mut mesh,
        &weights,
        Smoothing {
            iterations: 10,
            strength: 0.5,
            along_surface: false,
        },
    );
    assert!(mesh.positions[bump].y < 0.2);
    assert_eq!(mesh.positions[0], untouched);
}

#[test]
fn values_spread_evenly_between_known_points() {
    let points = (0..5)
        .flat_map(|x| [Vec3::new(x as f32, 0.0, 0.0), Vec3::new(x as f32, 1.0, 0.0)])
        .collect();
    let faces = (0..4u32).map(|x| [x * 2, x * 2 + 2, x * 2 + 3, x * 2 + 1]);
    let strip = Polymesh::from_polygons(points, faces);
    let known: Vec<Option<Vec<f32>>> = (0..10)
        .map(|point| match point / 2 {
            0 => Some(vec![1.0, 0.0]),
            4 => Some(vec![0.0, 1.0]),
            _ => None,
        })
        .collect();
    let filled = spread_values(&strip, &[true; 10], &known, 2);
    assert!(filled[0].is_none(), "known points stay with the caller");
    let middle = filled[4].as_ref().expect("a filled point");
    assert!((middle[0] - 0.5).abs() < 1e-3 && (middle[1] - 0.5).abs() < 1e-3);
    let near = filled[2].as_ref().expect("a filled point");
    assert!((near[0] - 0.75).abs() < 1e-3, "{near:?}");
}
