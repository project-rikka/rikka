use glam::Vec3;
use rikka_spatial::{Error, SegmentBvh, TriangleBvh};

use crate::support::{Rng, torus, triangle_distance_reference};

#[test]
fn closest_point_on_mesh_matches_brute_force() {
    let mesh = torus(48, 24, 1.0, 0.35);
    let bvh = TriangleBvh::new(mesh.positions.clone(), mesh.triangles.clone()).unwrap();
    let mut rng = Rng::new(70);
    for _ in 0..400 {
        let point = rng.vec3(-2.0, 2.0);
        let expected = (0..mesh.triangles.len())
            .map(|index| triangle_distance_reference(point, mesh.triangle(index)))
            .fold(f64::INFINITY, f64::min);
        let nearest = bvh.closest_point(point, f32::INFINITY).unwrap();
        assert!((f64::from(nearest.distance) - expected).abs() < 1e-5);
        let [a, b, c] = bvh.triangle(nearest.triangle);
        let rebuilt =
            a * nearest.barycentric.x + b * nearest.barycentric.y + c * nearest.barycentric.z;
        assert!(rebuilt.distance(nearest.point) < 1e-5);
    }
    assert!(bvh.closest_point(Vec3::splat(10.0), 1.0).is_none());
}

#[test]
fn patched_bvhs_answer_like_rebuilt_ones() {
    let mesh = torus(40, 20, 1.0, 0.3);
    let edges = mesh.edges();
    let mut triangles = TriangleBvh::new(mesh.positions.clone(), mesh.triangles.clone()).unwrap();
    let mut segments = SegmentBvh::new(mesh.positions.clone(), edges.clone()).unwrap();
    let mut rng = Rng::new(73);
    let mut positions = mesh.positions.clone();
    for _ in 0..4 {
        let moved: Vec<(u32, Vec3)> = (0..40)
            .map(|_| {
                let vertex = (rng.unit() * positions.len() as f32) as u32 % positions.len() as u32;
                (vertex, rng.vec3(-1.5, 1.5))
            })
            .collect();
        for &(vertex, position) in &moved {
            positions[vertex as usize] = position;
        }
        let touched = |corners: &[u32]| {
            corners
                .iter()
                .any(|corner| moved.iter().any(|(vertex, _)| vertex == corner))
        };
        let refit_triangles: Vec<u32> = (0..mesh.triangles.len() as u32)
            .filter(|&triangle| touched(&mesh.triangles[triangle as usize]))
            .collect();
        let refit_segments: Vec<u32> = (0..edges.len() as u32)
            .filter(|&segment| touched(&edges[segment as usize]))
            .collect();
        triangles.patch(&moved, &[], &refit_triangles).unwrap();
        segments.patch(&moved, &refit_segments).unwrap();
        let rebuilt_triangles =
            TriangleBvh::new(positions.clone(), mesh.triangles.clone()).unwrap();
        let rebuilt_segments = SegmentBvh::new(positions.clone(), edges.clone()).unwrap();
        for _ in 0..200 {
            let point = rng.vec3(-2.0, 2.0);
            let patched = triangles.closest_point(point, f32::INFINITY).unwrap();
            let fresh = rebuilt_triangles
                .closest_point(point, f32::INFINITY)
                .unwrap();
            assert!((patched.distance - fresh.distance).abs() < 1e-6);
            let patched = segments.nearest_to_point(point, f32::INFINITY).unwrap();
            let fresh = rebuilt_segments
                .nearest_to_point(point, f32::INFINITY)
                .unwrap();
            assert!((patched.distance - fresh.distance).abs() < 1e-6);
        }
    }
    assert!(
        triangles
            .patch(&[(u32::MAX, Vec3::ZERO)], &[], &[])
            .is_err()
    );
}

#[test]
fn out_of_range_indices_are_rejected() {
    let positions = vec![Vec3::ZERO, Vec3::X, Vec3::Y];
    assert_eq!(
        TriangleBvh::new(positions.clone(), vec![[0, 1, 2], [0, 3, 1]]).unwrap_err(),
        Error::IndexOutOfRange {
            element: 1,
            index: 3,
            len: 3
        }
    );
    assert_eq!(
        SegmentBvh::new(positions, vec![[0, 1], [7, 1]]).unwrap_err(),
        Error::IndexOutOfRange {
            element: 1,
            index: 7,
            len: 3
        }
    );
}
