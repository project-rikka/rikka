use glam::{EulerRot, Quat, Vec3};

pub(crate) fn point(point: Vec3) -> Vec3 {
    Vec3::new(-point.x, point.y, point.z)
}

pub(crate) fn rotation(rotation: Quat) -> Quat {
    Quat::from_xyzw(rotation.x, -rotation.y, -rotation.z, rotation.w)
}

pub(crate) fn from_euler(degrees: Vec3) -> Quat {
    let [x, y, z] = degrees.to_array().map(f32::to_radians);
    rotation(Quat::from_euler(EulerRot::YXZ, y, x, z))
}

pub(crate) fn to_euler(turn: Quat) -> Vec3 {
    let (y, x, z) = rotation(turn).to_euler(EulerRot::YXZ);
    Vec3::new(x, y, z).map(f32::to_degrees)
}
