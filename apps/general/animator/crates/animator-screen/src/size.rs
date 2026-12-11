use glam::{Mat4, Vec2, Vec3, Vec4};

pub const SMALLEST_SIDE: u32 = 128;
pub const LARGEST_SIDE: u32 = 1024;

const SHORT_STEP: u32 = 8;

#[must_use]
pub fn projected_extent(view_projection: Mat4, low: Vec3, high: Vec3, view: Vec2) -> Vec2 {
    let mut least = Vec2::splat(f32::INFINITY);
    let mut most = Vec2::splat(f32::NEG_INFINITY);
    for corner in 0..8u8 {
        let at = Vec3::new(
            if corner & 1 == 0 { low.x } else { high.x },
            if corner & 2 == 0 { low.y } else { high.y },
            if corner & 4 == 0 { low.z } else { high.z },
        );
        let clip = view_projection * Vec4::new(at.x, at.y, at.z, 1.0);
        if clip.w <= f32::EPSILON {
            return view;
        }
        let ndc = Vec2::new(clip.x, clip.y) / clip.w;
        least = least.min(ndc);
        most = most.max(ndc);
    }
    let least = least.clamp(Vec2::splat(-1.0), Vec2::splat(1.0));
    let most = most.clamp(Vec2::splat(-1.0), Vec2::splat(1.0));
    ((most - least).max(Vec2::ZERO) * 0.5) * view
}

#[must_use]
pub fn view_size(extent: Vec2, aspect: f32, limit: u32) -> (u32, u32) {
    let aspect = match aspect.is_finite() && aspect > 0.0 {
        true => aspect,
        false => 1.0,
    };
    let largest = 1 << (u32::BITS - 1 - limit.clamp(SMALLEST_SIDE, LARGEST_SIDE).leading_zeros());
    let wanted = extent.x.max(extent.y).max(1.0).ceil() as u32;
    let long = wanted.next_power_of_two().clamp(SMALLEST_SIDE, largest);
    let short = |long: u32, ratio: f32| {
        let side = (long as f32 / ratio).round() as u32;
        (side.div_ceil(SHORT_STEP) * SHORT_STEP).max(SHORT_STEP)
    };
    match aspect >= 1.0 {
        true => (long, short(long, aspect)),
        false => (short(long, 1.0 / aspect), long),
    }
}
