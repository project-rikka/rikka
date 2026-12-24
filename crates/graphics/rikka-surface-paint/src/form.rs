use glam::Vec3;
use rikka_polymesh::Polymesh;
use rikka_spatial::{Culling, Ray, TriangleBvh};

use crate::PARALLEL;

const RAYS: usize = 48;
const REACH: f32 = 0.12;
const LIFT: f32 = 1e-4;
const BEND: f32 = 2.5;

pub(crate) fn openness(mesh: &Polymesh, normals: &[Vec3]) -> Vec<f32> {
    let triangles = mesh.triangulate().points(mesh);
    let Ok(tree) = TriangleBvh::new(mesh.positions.clone(), triangles) else {
        return vec![1.0; mesh.point_count()];
    };
    let points: Vec<usize> = (0..mesh.point_count()).collect();
    PARALLEL.map(&points, |&point| {
        let normal = normals[point];
        if normal == Vec3::ZERO {
            return 1.0;
        }
        let (side, along) = normal.any_orthonormal_pair();
        let origin = mesh.positions[point] + normal * LIFT;
        let free: f32 = (0..RAYS)
            .map(|index| {
                let height = ((index as f32 + 0.5) / RAYS as f32).sqrt();
                let angle = index as f32 * 2.399_963;
                let out = (1.0 - height * height).max(0.0).sqrt();
                let direction = normal * height + (side * angle.cos() + along * angle.sin()) * out;
                Ray::new(origin, direction)
                    .and_then(|ray| tree.ray_cast(&ray, REACH, Culling::None))
                    .map_or(1.0, |hit| hit.distance / REACH)
            })
            .sum();
        free / RAYS as f32
    })
}

pub(crate) fn curvature(mesh: &Polymesh, normals: &[Vec3]) -> Vec<f32> {
    let mut sums = vec![(0.0f32, 0.0f32); mesh.point_count()];
    for &[a, b] in &mesh.edges {
        let (a, b) = (a as usize, b as usize);
        let along = (mesh.positions[b] - mesh.positions[a]).normalize_or_zero();
        let bend = (normals[b] - normals[a]).dot(along);
        for point in [a, b] {
            sums[point].0 += bend;
            sums[point].1 += 1.0;
        }
    }
    sums.into_iter()
        .map(|(sum, count)| (0.5 + sum / count.max(1.0) * BEND * 0.5).clamp(0.0, 1.0))
        .collect()
}
