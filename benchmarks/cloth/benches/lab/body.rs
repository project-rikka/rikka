use std::collections::HashMap;

use glam::{IVec3, Mat4, Vec3};
use rikka_model_core::Instance;
use rikka_physics_tailor::{Anchor, BodyShape, ClothAsset};

const CELL: f32 = 0.03;
const REACH: i32 = 3;

pub(crate) struct PosedBody {
    pub(crate) vertices: Vec<Vec3>,
    pub(crate) triangles: Vec<[u32; 3]>,
    cells: HashMap<IVec3, Vec<u32>>,
    solids: Vec<BodyShape>,
    palettes: Vec<Mat4>,
}

pub(crate) fn palettes(asset: &ClothAsset, instance: &Instance) -> Vec<Mat4> {
    instance
        .worlds()
        .iter()
        .zip(&asset.rest_worlds)
        .map(|(world, rest)| instance.transform() * *world * rest.inverse())
        .collect()
}

impl PosedBody {
    pub(crate) fn new(asset: &ClothAsset, palettes: &[Mat4]) -> PosedBody {
        let vertices: Vec<Vec3> = asset
            .body
            .vertices
            .iter()
            .map(|vertex| {
                vertex
                    .joints
                    .iter()
                    .zip(vertex.weights)
                    .filter(|(_, weight)| *weight > 0.0)
                    .map(|(joint, weight)| {
                        palettes[joint.index()].transform_point3(vertex.rest) * weight
                    })
                    .sum()
            })
            .collect();
        let mut cells: HashMap<IVec3, Vec<u32>> = HashMap::new();
        for (index, triangle) in asset.body.surfaces().enumerate() {
            let corners = triangle.map(|corner| vertices[corner as usize]);
            let low = cell(corners[0].min(corners[1]).min(corners[2]));
            let high = cell(corners[0].max(corners[1]).max(corners[2]));
            for x in low.x..=high.x {
                for y in low.y..=high.y {
                    for z in low.z..=high.z {
                        cells
                            .entry(IVec3::new(x, y, z))
                            .or_default()
                            .push(index as u32);
                    }
                }
            }
        }
        let worlds: Vec<Mat4> = palettes
            .iter()
            .zip(&asset.rest_worlds)
            .map(|(palette, rest)| *palette * *rest)
            .collect();
        PosedBody {
            vertices,
            triangles: asset.body.surfaces().collect(),
            cells,
            solids: asset
                .body
                .colliders
                .iter()
                .map(|collider| collider.placed(&worlds))
                .collect(),
            palettes: palettes.to_vec(),
        }
    }

    pub(crate) fn solid_distance(&self, point: Vec3) -> f32 {
        self.solids
            .iter()
            .map(|solid| solid.distance(point))
            .fold(f32::MAX, f32::min)
    }

    pub(crate) fn targets(&self, asset: &ClothAsset) -> Vec<Vec3> {
        asset
            .pieces
            .iter()
            .flat_map(|piece| piece.particles.iter())
            .map(|particle| match particle.anchor {
                Anchor::Skinned { joints, weights } => joints
                    .iter()
                    .zip(weights)
                    .filter(|(_, weight)| *weight > 0.0)
                    .map(|(joint, weight)| {
                        self.palettes[joint.index()].transform_point3(particle.rest) * weight
                    })
                    .sum(),
                Anchor::Surface {
                    triangle,
                    uv,
                    offset,
                } => {
                    let [a, b, c] =
                        self.triangles[triangle as usize].map(|at| self.vertices[at as usize]);
                    let normal = (b - a).cross(c - a).normalize_or_zero();
                    let tangent = (b - a - normal * normal.dot(b - a)).normalize_or_zero();
                    a * (1.0 - uv.x - uv.y)
                        + b * uv.x
                        + c * uv.y
                        + tangent * offset.x
                        + normal.cross(tangent) * offset.y
                        + normal * offset.z
                }
            })
            .collect()
    }

    pub(crate) fn signed_distance(&self, point: Vec3) -> Option<f32> {
        let home = cell(point);
        let mut best: Option<(f32, f32)> = None;
        for ring in 0..=REACH {
            if best.is_some_and(|(distance, _)| distance <= (ring - 1).max(0) as f32 * CELL) {
                break;
            }
            for x in -ring..=ring {
                for y in -ring..=ring {
                    for z in -ring..=ring {
                        if x.abs().max(y.abs()).max(z.abs()) != ring {
                            continue;
                        }
                        let Some(members) = self.cells.get(&(home + IVec3::new(x, y, z))) else {
                            continue;
                        };
                        for &member in members {
                            let [a, b, c] = self.triangles[member as usize]
                                .map(|at| self.vertices[at as usize]);
                            let (closest, on_face) = closest_on_triangle(point, a, b, c);
                            let away = point - closest;
                            let distance = away.length();
                            let normal = (b - a).cross(c - a).normalize_or_zero();
                            let plane = if on_face { away.dot(normal) } else { distance };
                            let better = match best {
                                None => true,
                                Some((nearest, facing)) => {
                                    distance < nearest - 1.0e-5
                                        || (distance < nearest + 1.0e-5
                                            && plane.abs() > facing.abs())
                                }
                            };
                            if better {
                                best = Some((distance, plane));
                            }
                        }
                    }
                }
            }
        }
        best.map(|(distance, plane)| if plane < 0.0 { -distance } else { distance })
    }
}

fn cell(point: Vec3) -> IVec3 {
    (point / CELL).floor().as_ivec3()
}

fn closest_on_triangle(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> (Vec3, bool) {
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return (a, false);
    }
    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return (b, false);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return (a + ab * (d1 / (d1 - d3)), false);
    }
    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return (c, false);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return (a + ac * (d2 / (d2 - d6)), false);
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        return (b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6))), false);
    }
    let denominator = 1.0 / (va + vb + vc);
    (a + ab * (vb * denominator) + ac * (vc * denominator), true)
}
