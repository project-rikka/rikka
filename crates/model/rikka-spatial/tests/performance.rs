use std::num::NonZeroUsize;

use glam::Vec3;
use rikka_spatial::{Aabb, Bvh, Culling, PointTree, Ray, TriangleBvh};

const COLUMNS: u32 = 708;
const ROWS: u32 = 707;
const QUERIES: usize = 100_000;

struct Sequence(u64);

impl Sequence {
    fn range(&mut self, low: f32, high: f32) -> f32 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut value = self.0;
        value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        let unit = ((value ^ (value >> 31)) >> 40) as f32 / (1u64 << 24) as f32;
        low + (high - low) * unit
    }

    fn vec3(&mut self, low: f32, high: f32) -> Vec3 {
        Vec3::new(
            self.range(low, high),
            self.range(low, high),
            self.range(low, high),
        )
    }
}

fn grid() -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let mut positions = Vec::new();
    for row in 0..=ROWS {
        for column in 0..=COLUMNS {
            let (u, v) = (column as f32 / COLUMNS as f32, row as f32 / ROWS as f32);
            positions.push(Vec3::new(
                u * 20.0 - 10.0,
                v * 20.0 - 10.0,
                (u * 31.0).sin() * (v * 17.0).cos() * 0.5,
            ));
        }
    }
    let stride = COLUMNS + 1;
    let mut triangles = Vec::new();
    for row in 0..ROWS {
        for column in 0..COLUMNS {
            let corner = row * stride + column;
            triangles.push([corner, corner + 1, corner + stride + 1]);
            triangles.push([corner, corner + stride + 1, corner + stride]);
        }
    }
    (positions, triangles)
}

#[test]
fn million_triangle_build_and_queries() {
    let (positions, triangles) = grid();
    assert!(triangles.len() >= 1_000_000);
    let bounds: Vec<Aabb> = triangles
        .iter()
        .map(|triangle| Aabb::from_triangle(triangle.map(|vertex| positions[vertex as usize])))
        .collect();

    let single = Bvh::builder().threads(NonZeroUsize::MIN).build(&bounds);
    let parallel = Bvh::new(&bounds);
    assert_eq!(single.node_count(), parallel.node_count());

    let mut bvh = TriangleBvh::new(positions.clone(), triangles).unwrap();
    let mut sequence = Sequence(90);
    let hits = (0..QUERIES)
        .filter(|_| {
            let origin = sequence.vec3(-10.0, 10.0) + Vec3::Z * 15.0;
            let target = Vec3::new(sequence.range(-9.0, 9.0), sequence.range(-9.0, 9.0), -1.0);
            let ray = Ray::new(origin, target - origin).unwrap();
            bvh.ray_cast(&ray, f32::INFINITY, Culling::None).is_some()
        })
        .count();
    assert_eq!(hits, QUERIES);

    let found = (0..QUERIES)
        .filter(|_| {
            let point = Vec3::new(
                sequence.range(-10.0, 10.0),
                sequence.range(-10.0, 10.0),
                sequence.range(-1.0, 1.0),
            );
            bvh.closest_point(point, f32::INFINITY).is_some()
        })
        .count();
    assert_eq!(found, QUERIES);

    let moved: Vec<Vec3> = positions
        .iter()
        .map(|position| *position + Vec3::Z * position.x.sin() * 0.05)
        .collect();
    bvh.set_positions(&moved);

    let duplicates = PointTree::new(positions.iter().copied()).find_duplicates(1e-4);
    assert_eq!(duplicates.merged_count(), 0);
}
