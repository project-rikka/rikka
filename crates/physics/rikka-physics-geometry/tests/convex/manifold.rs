use rikka_physics_math::{Transform, Vec3};

use crate::support::{close, close_vec};
use rikka_physics_geometry::{Cuboid, Manifold, PairCache, Shape, collide};

const SPECULATIVE: f32 = 0.02;

fn run(a: &Shape, b: &Shape, transform: Transform) -> Manifold {
    collide(a, b, transform, SPECULATIVE, &mut PairCache::default())
}

fn up(offset: f32) -> Transform {
    Transform::from_translation(Vec3::new(0.0, offset, 0.0))
}

fn assert_resting(manifold: &Manifold, count: u32, separation: f32) {
    assert_eq!(manifold.count, count, "{manifold:?}");
    assert!(close_vec(manifold.normal, Vec3::Y, 1.0e-4), "{manifold:?}");
    for point in manifold.points() {
        assert!(close(point.separation, separation, 1.0e-3), "{manifold:?}");
    }
}

#[test]
fn box_rests_on_box_with_four_points() {
    let ground: Shape = Cuboid::new(Vec3::new(2.0, 0.5, 2.0)).into();
    let block: Shape = Cuboid::new(Vec3::splat(0.5)).into();
    for gap in [-0.004, 0.0, 0.01] {
        let manifold = run(&ground, &block, up(1.0 + gap));
        assert_resting(&manifold, 4, gap);
        for point in manifold.points() {
            assert!(close(point.point.y, 0.5 + 0.5 * gap, 1.0e-4));
        }
    }
    assert!(run(&ground, &block, up(1.0 + 2.0 * SPECULATIVE)).is_empty());
}
