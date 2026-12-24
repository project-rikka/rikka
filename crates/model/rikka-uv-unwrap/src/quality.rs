use glam::Vec2;
use rikka_polymesh::Polymesh;
use rustc_hash::FxHashMap;

use crate::charts::Chart;

/// How well a UV map shows its surface.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Quality {
    /// The share of the unit square in use.
    pub covered: f32,
    /// The mean of how much longer one direction became than the other, from 1.
    pub stretch: f32,
    /// Faces laid out the wrong way round.
    pub turned_over: Vec<u32>,
    /// Faces that take no room.
    pub collapsed: Vec<u32>,
}

impl Quality {
    /// Judges the listed faces of a map with one place per corner.
    #[must_use]
    pub fn of(mesh: &Polymesh, faces: &[u32], uvs: &[Vec2]) -> Quality {
        judged(mesh, faces, |corner| uvs[corner])
    }

    /// Judges a chart by the points [`flatten`](crate::flatten) answered for its places.
    #[must_use]
    pub fn of_chart(mesh: &Polymesh, chart: &Chart, points: &[Vec2]) -> Quality {
        let points: FxHashMap<u32, Vec2> = chart
            .places
            .iter()
            .zip(points)
            .flat_map(|(corners, point)| corners.iter().map(|corner| (*corner, *point)))
            .collect();
        judged(mesh, &chart.faces, |corner| points[&(corner as u32)])
    }
}

/// How much longer one direction of every face became than the other, from 1. Infinite for faces
/// that lie the wrong way round or take no room.
#[must_use]
pub fn stretches(mesh: &Polymesh, uvs: &[Vec2]) -> Vec<f32> {
    (0..mesh.face_count() as u32)
        .map(|face| {
            let quality = Quality::of(mesh, &[face], uvs);
            match quality.turned_over.is_empty() && quality.collapsed.is_empty() {
                true => quality.stretch,
                false => f32::INFINITY,
            }
        })
        .collect()
}

fn judged(mesh: &Polymesh, faces: &[u32], uv: impl Fn(usize) -> Vec2) -> Quality {
    let mut quality = Quality::default();
    let mut surface = 0.0f32;
    for &face in faces {
        let corners: Vec<usize> = mesh.face(face as usize).collect();
        let mut signed = 0.0f32;
        for at in 1..corners.len() - 1 {
            let fan = [corners[0], corners[at], corners[at + 1]];
            let points = fan.map(|corner| mesh.positions[mesh.corner_verts[corner] as usize]);
            let flat = fan.map(&uv);
            let (first, second) = (points[1] - points[0], points[2] - points[0]);
            let area = first.cross(second).length() * 0.5;
            let mapped = (flat[1] - flat[0]).perp_dot(flat[2] - flat[0]) * 0.5;
            signed += mapped;
            surface += area;
            quality.covered += mapped.abs();
            quality.stretch += area * stretch(points.map(|point| point - points[0]), flat);
        }
        if signed.abs() < 1e-12 {
            quality.collapsed.push(face);
        } else if signed < 0.0 {
            quality.turned_over.push(face);
        }
    }
    quality.stretch /= surface.max(f32::MIN_POSITIVE);
    quality
}

fn stretch(points: [glam::Vec3; 3], uvs: [Vec2; 3]) -> f32 {
    let (first, second) = (uvs[1] - uvs[0], uvs[2] - uvs[0]);
    let area = first.perp_dot(second);
    if area.abs() < 1e-14 {
        return 10.0;
    }
    let along_u = (points[1] * second.y - points[2] * first.y) / area;
    let along_v = (points[2] * first.x - points[1] * second.x) / area;
    let (a, b, c) = (
        along_u.length_squared(),
        along_u.dot(along_v),
        along_v.length_squared(),
    );
    let spread = ((a - c).powi(2) + 4.0 * b * b).sqrt();
    let (large, small) = ((a + c + spread) * 0.5, (a + c - spread) * 0.5);
    (large.max(0.0).sqrt() / small.max(1e-20).sqrt()).min(10.0)
}
