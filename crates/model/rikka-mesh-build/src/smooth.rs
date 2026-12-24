use glam::Vec3;
use rikka_polymesh::Polymesh;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Smoothing {
    pub iterations: u32,
    /// How far a point goes towards the middle of its neighbours each time.
    pub strength: f32,
    /// Only slides points along the surface, which evens faces out without shrinking the shape.
    pub along_surface: bool,
}

/// Evens out the marked points by `weights` from 0 to 1. Rim points only move along the rim.
pub fn smooth(mesh: &mut Polymesh, weights: &[f32], smoothing: Smoothing) {
    let point_edges = mesh.point_edges();
    let kinds = mesh.edge_kinds();
    let neighbours: Vec<Vec<u32>> = (0..mesh.point_count())
        .map(|point| {
            let edges = point_edges.get(point);
            let on_rim = |edge: &&u32| kinds[**edge as usize] != rikka_polymesh::EdgeKind::Manifold;
            let is_rim = edges.iter().any(|edge| on_rim(&edge));
            edges
                .iter()
                .filter(|edge| !is_rim || on_rim(edge))
                .map(|&edge| {
                    let [a, b] = mesh.edges[edge as usize];
                    if a as usize == point { b } else { a }
                })
                .collect()
        })
        .collect();
    let before = mesh.positions.clone();
    for _ in 0..smoothing.iterations {
        let normals = match smoothing.along_surface {
            true => mesh.point_normals(),
            false => Vec::new(),
        };
        let current = mesh.positions.clone();
        for (point, around) in neighbours.iter().enumerate() {
            let weight = weights[point] * smoothing.strength;
            if weight <= 0.0 || around.is_empty() {
                continue;
            }
            let middle = around
                .iter()
                .map(|&other| current[other as usize])
                .sum::<Vec3>()
                / around.len() as f32;
            let mut step = middle - current[point];
            if let Some(&normal) = normals.get(point) {
                step -= normal * step.dot(normal);
            }
            mesh.positions[point] = current[point] + step * weight;
        }
    }
    for key in &mut mesh.shape_keys.keys {
        for (point, position) in key.positions.iter_mut().enumerate() {
            *position += mesh.positions[point] - before[point];
        }
    }
}
