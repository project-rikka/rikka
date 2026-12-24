use std::sync::Arc;

use glam::Vec3;
use rikka_spatial::TriangleBvh;
use rustc_hash::{FxHashMap, FxHashSet};
use smallvec::SmallVec;

const NO_WEIGHT: f32 = 1e-4;

/// A surface that tells above from below.
#[derive(Clone, Debug)]
pub struct Shell {
    tree: TriangleBvh,
    normals: Vec<Vec3>,
    welded: Vec<u32>,
    rim_edges: Arc<FxHashSet<[u32; 2]>>,
    on_rim: Vec<bool>,
}

/// The normal of every point, the mean of the faces around it by their angles there.
fn normals(positions: &[Vec3], triangles: &[[u32; 3]], welded: &[u32]) -> Vec<Vec3> {
    let mut sums = vec![Vec3::ZERO; positions.len()];
    for triangle in triangles {
        let points = triangle.map(|point| welded[point as usize] as usize);
        let [a, b, c] = points.map(|point| positions[point]);
        let normal = (b - a).cross(c - a).normalize_or_zero();
        for (own, next, last) in [(0, 1, 2), (1, 2, 0), (2, 0, 1)] {
            let at = |index: usize| positions[points[index]];
            let angle = (at(next) - at(own))
                .normalize_or_zero()
                .dot((at(last) - at(own)).normalize_or_zero())
                .clamp(-1.0, 1.0)
                .acos();
            sums[points[own]] += normal * angle;
        }
    }
    welded
        .iter()
        .map(|&first| sums[first as usize].normalize_or_zero())
        .collect()
}

/// The nearest spot of a surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touch {
    /// How far above the surface the point is; below is negative.
    pub height: f32,
    pub at: Vec3,
    pub normal: Vec3,
    pub triangle: u32,
    pub weights: Vec3,
    /// The spot lies on an open rim, so above and below mean little.
    pub on_rim: bool,
}

impl Shell {
    /// Points at one place count as one, so seams do not open the surface. Answers `None`
    /// without triangles.
    #[must_use]
    pub fn new(positions: &[Vec3], triangles: &[[u32; 3]]) -> Option<Shell> {
        let mut first: FxHashMap<[u32; 3], u32> = FxHashMap::default();
        let welded: Vec<u32> = positions
            .iter()
            .enumerate()
            .map(|(index, position)| {
                let key = (*position + Vec3::ZERO).to_array().map(f32::to_bits);
                *first.entry(key).or_insert(index as u32)
            })
            .collect();
        let mut edges: FxHashMap<[u32; 2], u32> = FxHashMap::default();
        for triangle in triangles {
            let points = triangle.map(|point| welded[point as usize]);
            for (own, next) in [(0, 1), (1, 2), (2, 0)] {
                let mut edge = [points[own], points[next]];
                edge.sort_unstable();
                *edges.entry(edge).or_default() += 1;
            }
        }
        let rim_edges: FxHashSet<[u32; 2]> = edges
            .into_iter()
            .filter(|(_, users)| *users == 1)
            .map(|(edge, _)| edge)
            .collect();
        let mut on_rim = vec![false; positions.len()];
        for point in rim_edges.iter().flatten() {
            on_rim[*point as usize] = true;
        }
        for index in 0..positions.len() {
            on_rim[index] = on_rim[welded[index] as usize];
        }
        let tree = TriangleBvh::new(positions.to_vec(), triangles.to_vec()).ok()?;
        (!tree.is_empty()).then_some(Shell {
            normals: normals(positions, triangles, &welded),
            tree,
            welded,
            rim_edges: Arc::new(rim_edges),
            on_rim,
        })
    }

    /// The same surface with its points at other places. What was joined stays joined.
    #[must_use]
    pub fn moved(&self, positions: Vec<Vec3>) -> Option<Shell> {
        let tree = self.tree.moved(positions).ok()?;
        Some(Shell {
            normals: normals(tree.positions(), tree.triangles(), &self.welded),
            tree,
            welded: self.welded.clone(),
            rim_edges: Arc::clone(&self.rim_edges),
            on_rim: self.on_rim.clone(),
        })
    }

    /// Whether a place on a triangle lies on a rim: on an edge of it, or at the end of one.
    fn is_rim(&self, corners: [u32; 3], weights: Vec3) -> bool {
        let near: SmallVec<[u32; 3]> = corners
            .into_iter()
            .zip(weights.to_array())
            .filter(|(_, weight)| *weight >= NO_WEIGHT)
            .map(|(corner, _)| self.welded[corner as usize])
            .collect();
        match near[..] {
            [point] => self.on_rim[point as usize],
            [a, b] => self.rim_edges.contains(&[a.min(b), a.max(b)]),
            _ => false,
        }
    }

    #[must_use]
    pub fn positions(&self) -> &[Vec3] {
        self.tree.positions()
    }

    #[must_use]
    pub fn triangles(&self) -> &[[u32; 3]] {
        self.tree.triangles()
    }

    #[must_use]
    pub fn normal(&self, point: usize) -> Vec3 {
        self.normals[point]
    }

    #[must_use]
    pub fn touch(&self, point: Vec3, reach: f32) -> Option<Touch> {
        let nearest = self.tree.closest_point(point, reach)?;
        let corners = self.tree.triangles()[nearest.triangle as usize];
        let weights = nearest.barycentric;
        let normal = corners
            .iter()
            .zip(weights.to_array())
            .map(|(&corner, weight)| self.normals[corner as usize] * weight)
            .sum::<Vec3>()
            .normalize_or_zero();
        let away = point - nearest.point;
        let side = if away.dot(normal) < 0.0 { -1.0 } else { 1.0 };
        let on_rim = self.is_rim(corners, weights);
        Some(Touch {
            height: nearest.distance * side,
            at: nearest.point,
            normal,
            triangle: nearest.triangle,
            weights,
            on_rim,
        })
    }
}
