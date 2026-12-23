use glam::Vec2;
use rikka_model_core::UvTransform;

pub(crate) fn from_upper_left(transform: UvTransform) -> UvTransform {
    moved(transform, 1.0)
}

pub(crate) fn from_lower_left(transform: UvTransform) -> UvTransform {
    moved(transform, -1.0)
}

fn moved(transform: UvTransform, side: f32) -> UvTransform {
    let UvTransform {
        offset,
        scale,
        rotation,
    } = transform;
    UvTransform {
        offset: Vec2::new(
            offset.x + side * rotation.sin() * scale.y,
            1.0 - offset.y - rotation.cos() * scale.y,
        ),
        scale,
        rotation,
    }
}
