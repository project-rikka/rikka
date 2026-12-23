use std::collections::BTreeMap;

use glam::{Vec2, Vec3};
use rikka_spatial::{PointTree, TriangleBvh};
use rustc_hash::{FxHashMap, FxHashSet};

use super::table;
use crate::PARALLEL;
use crate::key::Key;
use crate::mesh::Mesh;
use crate::reference::ElementRef;

const GRAIN: usize = 1024;

/// How two meshes differ when their ids say nothing about each other.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SurfaceDifference {
    /// The largest distance from a point of either surface to the other one, in metres.
    pub max_distance: f32,
    pub mean_distance: f32,
    /// The largest distance within every region of the mesh before.
    pub regions: BTreeMap<Key, f32>,
    /// The largest shift of texture coordinates at the same place, for maps both have.
    pub uvs: BTreeMap<Key, f32>,
    /// The largest share of weight that moved to other bones at the same place.
    pub max_weight_shift: f32,
}

struct Surface<'a> {
    mesh: &'a Mesh,
    triangles: Vec<[u32; 3]>,
    corners: Vec<[u32; 3]>,
    tree: Option<TriangleBvh>,
}

impl<'a> Surface<'a> {
    fn new(mesh: &'a Mesh) -> Surface<'a> {
        let split = mesh.triangles();
        let triangles: Vec<[u32; 3]> = split
            .corners
            .iter()
            .map(|corners| corners.map(|corner| mesh.corners[corner as usize]))
            .collect();
        Surface {
            mesh,
            tree: TriangleBvh::new(mesh.positions.to_vec(), triangles.clone())
                .ok()
                .filter(|tree| !tree.is_empty()),
            triangles,
            corners: split.corners,
        }
    }

    fn weights(&self, triangle: usize, barycentric: Vec3) -> FxHashMap<&'a ElementRef, f32> {
        let mut blended = FxHashMap::default();
        if let Some(weights) = &self.mesh.weights {
            for (corner, share) in self.triangles[triangle]
                .into_iter()
                .zip(barycentric.to_array())
            {
                add_weights(&mut blended, weights, corner as usize, share);
            }
        }
        blended
    }
}

fn add_weights<'a>(
    blended: &mut FxHashMap<&'a ElementRef, f32>,
    weights: &'a crate::mesh::Weights,
    point: usize,
    share: f32,
) {
    let total: f32 = weights.row(point).map(|(_, weight)| weight).sum();
    if total > 0.0 {
        for (joint, weight) in weights.row(point) {
            *blended.entry(&weights.joints[joint as usize]).or_default() += share * weight / total;
        }
    }
}

fn distances(from: &Mesh, to: &Surface<'_>) -> Vec<f32> {
    let Some(tree) = &to.tree else {
        return Vec::new();
    };
    PARALLEL.grain(GRAIN).collect(from.point_count(), |point| {
        tree.closest_point(from.positions[point], f32::INFINITY)
            .map_or(0.0, |nearest| nearest.distance)
    })
}

/// Compares two meshes by place instead of by id.
#[must_use]
pub fn compare_surfaces(before: &Mesh, after: &Mesh) -> SurfaceDifference {
    let (old, new) = (Surface::new(before), Surface::new(after));
    let (out, back) = (distances(before, &new), distances(after, &old));
    let count = (out.len() + back.len()).max(1) as f32;
    let regions = before
        .regions
        .iter()
        .map(|(key, region)| {
            let largest = region
                .faces
                .iter()
                .filter_map(|&id| before.face_index(id))
                .flat_map(|face| before.face_corners(face))
                .filter_map(|corner| out.get(before.corners[corner] as usize))
                .copied()
                .fold(0.0, f32::max);
            (key.clone(), largest)
        })
        .collect();
    SurfaceDifference {
        max_distance: out.iter().chain(&back).copied().fold(0.0, f32::max),
        mean_distance: out.iter().chain(&back).sum::<f32>() / count,
        regions,
        uvs: uv_shifts(&old, &new),
        max_weight_shift: weight_shift(&old, after),
    }
}

fn uv_shifts(old: &Surface<'_>, new: &Surface<'_>) -> BTreeMap<Key, f32> {
    let Some(tree) = &old.tree else {
        return BTreeMap::new();
    };
    let shared: Vec<(&Key, &[Vec2], &[Vec2])> = new
        .mesh
        .uv_maps
        .iter()
        .filter_map(|map| {
            let before = old.mesh.uv_map(map.key.as_str())?;
            Some((&map.key, &before.values[..], &map.values[..]))
        })
        .collect();
    let largest = PARALLEL
        .grain(GRAIN)
        .map_chunks(new.triangles.len(), |triangles| {
            let mut largest = vec![0f32; shared.len()];
            for triangle in triangles {
                let points =
                    new.triangles[triangle].map(|point| new.mesh.positions[point as usize]);
                let center = (points[0] + points[1] + points[2]) / 3.0;
                let Some(nearest) = tree.closest_point(center, f32::INFINITY) else {
                    continue;
                };
                for (slot, (_, before, after)) in largest.iter_mut().zip(&shared) {
                    let blend = |values: &[Vec2], corners: [u32; 3], shares: [f32; 3]| {
                        corners
                            .into_iter()
                            .zip(shares)
                            .map(|(corner, share)| values[corner as usize] * share)
                            .sum::<Vec2>()
                    };
                    let old_uv = blend(
                        before,
                        old.corners[nearest.triangle as usize],
                        nearest.barycentric.to_array(),
                    );
                    let new_uv = blend(after, new.corners[triangle], [1.0 / 3.0; 3]);
                    *slot = slot.max(old_uv.distance(new_uv));
                }
            }
            largest
        });
    shared
        .iter()
        .enumerate()
        .map(|(at, (key, _, _))| {
            let largest = largest.iter().map(|chunk| chunk[at]).fold(0.0, f32::max);
            ((*key).clone(), largest)
        })
        .collect()
}

fn weight_shift(old: &Surface<'_>, after: &Mesh) -> f32 {
    let (Some(tree), Some(weights)) = (&old.tree, &after.weights) else {
        return 0.0;
    };
    PARALLEL
        .grain(GRAIN)
        .collect(after.point_count(), |point| {
            let Some(nearest) = tree.closest_point(after.positions[point], f32::INFINITY) else {
                return 0.0;
            };
            let before = old.weights(nearest.triangle as usize, nearest.barycentric);
            let mut now = FxHashMap::default();
            add_weights(&mut now, weights, point, 1.0);
            let joints: FxHashSet<&ElementRef> =
                before.keys().copied().chain(now.keys().copied()).collect();
            let held = |blended: &FxHashMap<&ElementRef, f32>, joint: &ElementRef| {
                blended.get(joint).copied().unwrap_or(0.0)
            };
            joints
                .into_iter()
                .map(|joint| (held(&before, joint) - held(&now, joint)).abs())
                .sum::<f32>()
                / 2.0
        })
        .into_iter()
        .fold(0.0, f32::max)
}

/// How many elements of a rebuilt mesh took over old ids.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Adopted {
    pub points: usize,
    pub faces: usize,
}

impl Mesh {
    /// Gives a rebuilt mesh the ids and the lineage of the one it replaces, wherever a face has
    /// the same points at the same places. Everything else gets new ids.
    pub fn adopt_ids(&mut self, from: &Mesh, tolerance: f32) -> Adopted {
        let tree = PointTree::new(from.positions.iter().copied());
        let own = PointTree::new(self.positions.iter().copied());
        let mut candidates: Vec<Option<u32>> = vec![None; self.point_count()];
        for (point, candidate) in candidates.iter_mut().enumerate() {
            *candidate = tree
                .nearest(self.positions[point])
                .filter(|nearest| nearest.distance <= tolerance)
                .filter(|nearest| {
                    own.nearest(nearest.position)
                        .is_some_and(|back| back.index as usize == point)
                })
                .map(|nearest| from.points[nearest.index as usize]);
        }
        let mut known: FxHashMap<Vec<u32>, Vec<usize>> = FxHashMap::default();
        for face in 0..from.face_count() {
            let points = from.corners[from.face_corners(face)]
                .iter()
                .map(|&point| from.points[point as usize])
                .collect();
            known.entry(cycle(points)).or_default().push(face);
        }
        let mut faces: Vec<Option<u32>> = vec![None; self.face_count()];
        let mut confirmed = vec![false; self.point_count()];
        let mut taken = FxHashSet::default();
        for (face, id) in faces.iter_mut().enumerate() {
            let corners = &self.corners[self.face_corners(face)];
            let points: Option<Vec<u32>> = corners
                .iter()
                .map(|&point| candidates[point as usize])
                .collect();
            let old = points
                .and_then(|points| known.get(&cycle(points)))
                .and_then(|faces| faces.iter().copied().find(|face| !taken.contains(face)));
            if let Some(old) = old {
                taken.insert(old);
                *id = Some(from.faces[old]);
                for &point in corners {
                    confirmed[point as usize] = true;
                }
            }
        }
        for (candidate, confirmed) in candidates.iter_mut().zip(confirmed) {
            if !confirmed {
                *candidate = None;
            }
        }
        let adopted = Adopted {
            points: candidates.iter().flatten().count(),
            faces: faces.iter().flatten().count(),
        };
        let mut next = [from.next_point_id, from.next_face_id];
        let settle = |ids: Vec<Option<u32>>, next: &mut u32| -> Vec<u32> {
            ids.into_iter()
                .map(|id| {
                    id.unwrap_or_else(|| {
                        *next += 1;
                        *next - 1
                    })
                })
                .collect()
        };
        let points = settle(candidates, &mut next[0]);
        let faces = settle(faces, &mut next[1]);
        let renumbered = table::renumbered(self, &points, &faces, from.lineage, next);
        *self = renumbered.expect("renumbering keeps every element");
        adopted
    }
}

fn cycle(mut points: Vec<u32>) -> Vec<u32> {
    let start = (0..points.len())
        .min_by_key(|&at| {
            let mut turned = points[at..].to_vec();
            turned.extend_from_slice(&points[..at]);
            turned
        })
        .unwrap_or(0);
    points.rotate_left(start);
    points
}
