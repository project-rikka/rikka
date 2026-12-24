use bytemuck::{Pod, Zeroable};
use glam::Vec2;
use rikka_spatial::{Culling, Ray, TriangleBvh};

use crate::PARALLEL;
use crate::canvas::{Canvas, Facet};
use crate::program::Watcher;

const SIGHT_MARGIN: f32 = 2e-3;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct Texel {
    pub(crate) position: [f32; 3],
    pub(crate) openness: f32,
    pub(crate) normal: [f32; 3],
    pub(crate) curvature: f32,
    pub(crate) uv: [f32; 2],
    pub(crate) regions: u32,
    pub(crate) seen: u32,
}

const _: () = assert!(size_of::<Texel>() == 48);

#[derive(Debug, Default)]
pub(crate) struct Texels {
    pub(crate) places: Vec<u32>,
    /// The triangle every texel lies on.
    pub(crate) owners: Vec<u32>,
    pub(crate) texels: Vec<Texel>,
}

impl Texels {
    pub(crate) fn new(canvas: &Canvas, size: u32) -> Texels {
        let count = size as usize * size as usize;
        let mut owners = vec![u32::MAX; count];
        let mut nearness = vec![f32::NEG_INFINITY; count];
        let side = size as f32;
        for (index, facet) in canvas.triangles.iter().enumerate() {
            let points = facet
                .uvs
                .map(|uv| Vec2::new(uv.x * side - 0.5, (1.0 - uv.y) * side - 0.5));
            let low = points[0].min(points[1]).min(points[2]).floor();
            let high = points[0].max(points[1]).max(points[2]).ceil();
            let area = (points[1] - points[0]).perp_dot(points[2] - points[0]);
            if area.abs() < 1e-9 || !area.is_finite() {
                continue;
            }
            let row_range = low.y.max(0.0) as u32..=high.y.clamp(-1.0, side - 1.0).max(0.0) as u32;
            for y in row_range {
                for x in low.x.max(0.0) as u32..=high.x.clamp(-1.0, side - 1.0).max(0.0) as u32 {
                    let weights = weights(points, area, Vec2::new(x as f32, y as f32));
                    let edge = weights.iter().copied().fold(f32::INFINITY, f32::min);
                    let place = (y * size + x) as usize;
                    let spread = 0.75 * reach(points, area);
                    if edge >= -spread && edge.min(0.0) > nearness[place] {
                        nearness[place] = edge.min(0.0);
                        owners[place] = index as u32;
                    }
                }
            }
        }
        let places: Vec<u32> = (0..count as u32)
            .filter(|&place| owners[place as usize] != u32::MAX)
            .collect();
        let owners: Vec<u32> = places.iter().map(|&place| owners[place as usize]).collect();
        let indices: Vec<u32> = (0..places.len() as u32).collect();
        let texels = PARALLEL.map(&indices, |&index| {
            let place = places[index as usize];
            let facet = &canvas.triangles[owners[index as usize] as usize];
            let [a, b, c] = shares(facet, place, size);
            let mix = |values: [f32; 3]| values[0] * a + values[1] * b + values[2] * c;
            let position = facet.positions[0] * a + facet.positions[1] * b + facet.positions[2] * c;
            let normal = facet.normals[0] * a + facet.normals[1] * b + facet.normals[2] * c;
            Texel {
                position: position.to_array(),
                openness: mix(facet.openness),
                normal: normal.normalize_or_zero().to_array(),
                curvature: mix(facet.curvature),
                uv: (facet.uvs[0] * a + facet.uvs[1] * b + facet.uvs[2] * c).to_array(),
                regions: facet.regions,
                seen: 0,
            }
        });
        Texels {
            places,
            owners,
            texels,
        }
    }

    pub(crate) fn look(&mut self, canvas: &Canvas, watchers: &[Watcher]) {
        if watchers.is_empty() {
            return;
        }
        let corners = canvas.triangles.iter().map(|facet| facet.positions);
        let Ok(tree) = TriangleBvh::from_triangles(corners) else {
            return;
        };
        let seen = PARALLEL.map(&self.texels, |texel| {
            let position = glam::Vec3::from_array(texel.position);
            watchers
                .iter()
                .enumerate()
                .filter(|(_, watcher)| {
                    let (towards, distance) = watcher.from(position);
                    let start = position + towards * SIGHT_MARGIN;
                    let hit = Ray::new(start, towards)
                        .and_then(|ray| tree.ray_cast(&ray, distance, Culling::None));
                    hit.is_none()
                })
                .fold(0u32, |seen, (bit, _)| seen | 1 << bit)
        });
        for (texel, seen) in self.texels.iter_mut().zip(seen) {
            texel.seen = seen;
        }
    }
}

/// How near a texel is to each corner of a triangle, on the triangle at the most.
pub(crate) fn shares(facet: &Facet, place: u32, size: u32) -> [f32; 3] {
    let side = size as f32;
    let at = Vec2::new((place % size) as f32, (place / size) as f32);
    let points = facet
        .uvs
        .map(|uv| Vec2::new(uv.x * side - 0.5, (1.0 - uv.y) * side - 0.5));
    let area = (points[1] - points[0]).perp_dot(points[2] - points[0]);
    let raw = weights(points, area, at).map(|weight| weight.max(0.0));
    let total: f32 = raw.iter().sum();
    raw.map(|weight| weight / total)
}

fn weights(points: [Vec2; 3], area: f32, at: Vec2) -> [f32; 3] {
    let across = |a: Vec2, b: Vec2| (b - a).perp_dot(at - a) / area;
    [
        across(points[1], points[2]),
        across(points[2], points[0]),
        across(points[0], points[1]),
    ]
}

fn reach(points: [Vec2; 3], area: f32) -> f32 {
    let longest = points[0]
        .distance(points[1])
        .max(points[1].distance(points[2]))
        .max(points[2].distance(points[0]));
    longest / area.abs()
}
