use animator_geometry::{Filter, PosedMesh, RestPose};
use rikka_model_core::Model;
use rikka_model_core::glam::{Vec2, Vec3};

const SHOULDER_SHARE: f32 = 0.6;
const SLICES: usize = 64;
const FLAT: f32 = 1e-4;

#[derive(Clone, Copy, Debug)]
struct Slice {
    low: Vec2,
    high: Vec2,
    top: f32,
}

impl Slice {
    fn span(&self) -> f32 {
        let size = self.high - self.low;
        size.x.max(size.y)
    }

    fn take(&mut self, at: Vec3) {
        self.low = self.low.min(Vec2::new(at.x, at.z));
        self.high = self.high.max(Vec2::new(at.x, at.z));
        self.top = self.top.max(at.y);
    }
}

#[must_use]
pub fn hang_point(model: &Model) -> Option<Vec3> {
    let posed = PosedMesh::new(&RestPose::new(model), Filter::All);
    let triangles: Vec<[Vec3; 3]> = posed
        .triangles()
        .iter()
        .map(|triangle| posed.corners(triangle))
        .collect();
    let (bottom, top) = triangles
        .iter()
        .flatten()
        .fold((f32::MAX, f32::MIN), |(low, high), at| {
            (low.min(at.y), high.max(at.y))
        });
    if triangles.is_empty() {
        return None;
    }
    let height = top - bottom;
    if height <= FLAT {
        let mut whole = empty();
        triangles.iter().flatten().for_each(|at| whole.take(*at));
        let centre = (whole.low + whole.high) * 0.5;
        return Some(Vec3::new(centre.x, top, centre.y));
    }
    let thickness = height / SLICES as f32;
    let mut slices = vec![empty(); SLICES];
    for triangle in &triangles {
        let (low, high) = triangle
            .iter()
            .fold((f32::MAX, f32::MIN), |(low, high), at| {
                (low.min(at.y), high.max(at.y))
            });
        let first = slice_of(low, bottom, thickness);
        let last = slice_of(high, bottom, thickness);
        for (index, slice) in slices.iter_mut().enumerate().take(last + 1).skip(first) {
            let from = bottom + thickness * index as f32;
            for at in band(triangle, from, from + thickness) {
                slice.take(at);
            }
        }
    }
    let widest = slices.iter().map(Slice::span).fold(0.0, f32::max);
    let shoulders = slices
        .iter()
        .rev()
        .find(|slice| slice.top > f32::MIN && slice.span() >= widest * SHOULDER_SHARE)?;
    let centre = (shoulders.low + shoulders.high) * 0.5;
    Some(Vec3::new(centre.x, shoulders.top, centre.y))
}

fn empty() -> Slice {
    Slice {
        low: Vec2::splat(f32::MAX),
        high: Vec2::splat(f32::MIN),
        top: f32::MIN,
    }
}

fn slice_of(height: f32, bottom: f32, thickness: f32) -> usize {
    (((height - bottom) / thickness) as usize).min(SLICES - 1)
}

fn band(triangle: &[Vec3; 3], low: f32, high: f32) -> Vec<Vec3> {
    let above = clip(triangle, |at| at.y - low);
    clip(&above, |at| high - at.y)
}

fn clip(polygon: &[Vec3], inside: impl Fn(Vec3) -> f32) -> Vec<Vec3> {
    let mut kept = Vec::with_capacity(polygon.len() + 2);
    for (index, &from) in polygon.iter().enumerate() {
        let to = polygon[(index + 1) % polygon.len()];
        let (here, there) = (inside(from), inside(to));
        if here >= 0.0 {
            kept.push(from);
        }
        if (here >= 0.0) != (there >= 0.0) {
            kept.push(from + (to - from) * (here / (here - there)));
        }
    }
    kept
}
