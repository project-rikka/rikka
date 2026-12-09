use std::f32::consts::{PI, TAU};

use glam::{Mat4, Vec3};
use rikka_model_core::Instance;
use rikka_physics_tailor::{BodyShape, ClothAsset};

const RINGS: u32 = 10;
const SEGMENTS: u32 = 16;

pub(crate) struct Solids {
    pub(crate) positions: Vec<Vec3>,
    pub(crate) triangles: Vec<[u32; 3]>,
}

impl Solids {
    pub(crate) fn posed(asset: &ClothAsset, instance: &Instance) -> Solids {
        let worlds: Vec<Mat4> = instance
            .worlds()
            .iter()
            .map(|world| instance.transform() * *world)
            .collect();
        let mut solids = Solids {
            positions: Vec::new(),
            triangles: Vec::new(),
        };
        for collider in &asset.body.colliders {
            match collider.placed(&worlds) {
                BodyShape::Tapered { ends, radii } => {
                    let centre = 0.5 * (ends[0] + ends[1]);
                    let shape = BodyShape::Tapered { ends, radii };
                    solids.star(centre, |ray| march(&shape, centre, ray));
                }
                BodyShape::Hull { planes } => {
                    let inside = interior(&planes);
                    solids.star(inside, |ray| {
                        planes
                            .iter()
                            .filter_map(|(normal, offset)| {
                                let along = normal.dot(ray);
                                (along > 1.0e-6).then(|| (offset - normal.dot(inside)) / along)
                            })
                            .fold(f32::MAX, f32::min)
                            .min(2.0)
                    });
                }
            }
        }
        solids
    }

    fn star(&mut self, centre: Vec3, radius: impl Fn(Vec3) -> f32) {
        let base = self.positions.len() as u32;
        for ring in 0..=RINGS {
            let polar = PI * ring as f32 / RINGS as f32;
            for segment in 0..SEGMENTS {
                let around = TAU * segment as f32 / SEGMENTS as f32;
                let ray = Vec3::new(
                    polar.sin() * around.cos(),
                    polar.cos(),
                    polar.sin() * around.sin(),
                );
                self.positions.push(centre + ray * radius(ray));
            }
        }
        for ring in 0..RINGS {
            for segment in 0..SEGMENTS {
                let next = (segment + 1) % SEGMENTS;
                let at = |ring: u32, segment: u32| base + ring * SEGMENTS + segment;
                self.triangles
                    .push([at(ring, segment), at(ring, next), at(ring + 1, segment)]);
                self.triangles
                    .push([at(ring, next), at(ring + 1, next), at(ring + 1, segment)]);
            }
        }
    }
}

fn interior(planes: &[(Vec3, f32)]) -> Vec3 {
    let mut point = Vec3::ZERO;
    for _ in 0..64 {
        for (normal, offset) in planes {
            let depth = normal.dot(point) - offset;
            if depth > -1.0e-3 {
                point -= *normal * (depth + 1.0e-3);
            }
        }
    }
    let (mut low, mut high) = (Vec3::ZERO, Vec3::ZERO);
    for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
        let reach = |ray: Vec3| {
            planes
                .iter()
                .filter_map(|(normal, offset)| {
                    let along = normal.dot(ray);
                    (along > 1.0e-6).then(|| (offset - normal.dot(point)) / along)
                })
                .fold(2.0f32, f32::min)
        };
        high += axis * reach(axis);
        low -= axis * reach(-axis);
    }
    point + 0.5 * (low + high)
}

fn march(shape: &BodyShape, centre: Vec3, ray: Vec3) -> f32 {
    let mut travelled = 0.0;
    for _ in 0..48 {
        let depth = shape.distance(centre + ray * travelled);
        if depth.abs() < 1.0e-4 {
            break;
        }
        travelled -= depth;
    }
    travelled.max(0.0)
}
