use std::f32::consts::FRAC_2_PI;

use glam::Vec3;
use rikka_mesh_edit::math::normal_tri;

pub(crate) fn interpolation_weights(triangle: [Vec3; 3], point: Vec3) -> Vec3 {
    let [a, b, c] = triangle;
    let normal = normal_tri(a, b, c).abs();
    let (i, j) = if normal.z >= normal.x && normal.z >= normal.y {
        (0, 1)
    } else if normal.y >= normal.x && normal.y >= normal.z {
        (0, 2)
    } else {
        (1, 2)
    };
    let area = |p: Vec3, q: Vec3, r: Vec3| {
        0.5 * ((p[i] - q[i]) * (q[j] - r[j]) + (p[j] - q[j]) * (r[i] - q[i]))
    };
    let weights = Vec3::new(area(b, c, point), area(c, a, point), area(a, b, point));
    let total = weights.x + weights.y + weights.z;
    let scaled = weights * (1.0 / total);
    match scaled.is_finite() {
        true => scaled,
        false => Vec3::splat(1.0 / 3.0),
    }
}

pub(crate) fn manhattan_length(vector: Vec3) -> f32 {
    vector.abs().element_sum()
}

pub(crate) fn mid_angle_weighted(first: Vec3, second: Vec3) -> Vec3 {
    let sum = first + second;
    let length = sum.length();
    let direction = match length * length > 1.0e-35 {
        true => sum / length,
        false => Vec3::ZERO,
    };
    direction * (FRAC_2_PI * 2.0 * (length / 2.0).acos())
}

pub(crate) fn shell_distance(first: Vec3, second: Vec3) -> f32 {
    let cosine = first.dot(second).abs();
    match cosine < 1.0e-8 {
        true => 1.0,
        false => 1.0 / cosine,
    }
}
