use glam::{Mat3, Mat4, Quat, Vec3};
use rikka_model_core::Transform;
use rikka_rk3d::{ElementRef, Mesh, MmdJoint, MmdPart, Scope};

pub(crate) fn blended(row: impl IntoIterator<Item = (Mat4, f32)>, otherwise: Mat4) -> Mat4 {
    let mut sum = Mat4::ZERO;
    let mut total = 0.0;
    for (matrix, weight) in row {
        sum += matrix * weight;
        total += weight;
    }
    match total > 0.0 {
        true => sum * total.recip(),
        false => otherwise,
    }
}

pub(crate) fn normal_matrix(matrix: Mat4) -> Mat3 {
    let linear = Mat3::from_mat4(matrix);
    match linear.determinant().abs() > f32::MIN_POSITIVE {
        true => linear.inverse().transpose(),
        false => Mat3::IDENTITY,
    }
}

pub(crate) fn follow(
    mesh: &mut Mesh,
    home: &Scope,
    attach: Option<&ElementRef>,
    moved: impl Fn(&ElementRef) -> Option<Mat4>,
) {
    let of = |bone: &ElementRef| moved(&bone.resolved(home));
    let hanging = attach.and_then(of).unwrap_or(Mat4::IDENTITY);
    let matrices: Vec<Mat4> = match &mesh.weights {
        None => vec![hanging; mesh.point_count()],
        Some(weights) => {
            let joints: Vec<Option<Mat4>> = weights.joints.iter().map(of).collect();
            (0..mesh.point_count())
                .map(|point| {
                    let row = weights
                        .row(point)
                        .filter_map(|(joint, weight)| Some((joints[joint as usize]?, weight)));
                    blended(row, hanging)
                })
                .collect()
        }
    };
    if matrices.iter().any(|matrix| *matrix != Mat4::IDENTITY) {
        transform(mesh, &matrices);
    }
}

fn transform(mesh: &mut Mesh, matrices: &[Mat4]) {
    let turns: Vec<Mat3> = matrices.iter().copied().map(normal_matrix).collect();
    for (position, matrix) in mesh.positions.edit().iter_mut().zip(matrices) {
        *position = matrix.transform_point3(*position);
    }
    if !mesh.normals.is_empty() {
        let corners = mesh.corners.clone();
        for (normal, &point) in mesh.normals.edit().iter_mut().zip(corners.iter()) {
            *normal = (turns[point as usize] * *normal).normalize_or(Vec3::Y);
        }
    }
    let points = mesh.points.clone();
    let place = |id: u32| points.binary_search(&id).ok();
    let ids = mesh.spherical.points.clone();
    for column in [
        &mut mesh.spherical.centers,
        &mut mesh.spherical.first_radii,
        &mut mesh.spherical.second_radii,
    ] {
        for (value, &id) in column.edit().iter_mut().zip(ids.iter()) {
            if let Some(point) = place(id) {
                *value = matrices[point].transform_point3(*value);
            }
        }
    }
    for morph in &mut mesh.morphs {
        let shapes = std::iter::once(&mut morph.shape)
            .chain(morph.between.values_mut().map(|between| &mut between.shape));
        for shape in shapes {
            let ids = shape.points.clone();
            for (delta, &id) in shape.positions.edit().iter_mut().zip(ids.iter()) {
                if let Some(point) = place(id) {
                    *delta = matrices[point].transform_vector3(*delta);
                }
            }
            let ids = shape.normals.corners.clone();
            for (delta, &[_, id, _]) in shape.normals.values.edit().iter_mut().zip(ids.iter()) {
                if let Some(point) = place(id) {
                    *delta = turns[point] * *delta;
                }
            }
        }
    }
}

pub(crate) fn carried(moved: Mat4, position: Vec3, rotation: Quat) -> (Vec3, Quat) {
    (
        moved.transform_point3(position),
        Transform::from_matrix(moved).rotation * rotation,
    )
}

pub(crate) fn joint_bone<'m>(mmd: &'m MmdPart, joint: &MmdJoint) -> Option<&'m ElementRef> {
    let second = joint.second.as_ref()?;
    let body = mmd.bodies.iter().find(|body| body.key == second.key)?;
    body.bone.as_ref()
}
