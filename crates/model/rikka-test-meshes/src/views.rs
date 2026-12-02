use glam::Vec3;
use rikka_mesh_edit::EditMesh;

#[must_use]
pub fn bounds(mesh: &EditMesh) -> (Vec3, Vec3) {
    let mut low = Vec3::splat(f32::INFINITY);
    let mut high = Vec3::splat(f32::NEG_INFINITY);
    for vert in mesh.verts() {
        let position = mesh.position(vert);
        low = low.min(position);
        high = high.max(position);
    }
    match low.is_finite() && high.is_finite() {
        true => (low, high),
        false => (Vec3::splat(-1.0), Vec3::splat(1.0)),
    }
}
