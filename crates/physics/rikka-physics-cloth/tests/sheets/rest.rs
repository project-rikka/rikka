use crate::support::Sheet;
use glam::{Mat4, Quat, Vec3};
use rikka_model_core::{NodeId, Transform};
use rikka_physics_cloth::Cloth;
use rikka_physics_tailor::PieceKind;

const POSITION_TOLERANCE: f32 = 1.0e-4;
const DIRECTION_TOLERANCE: f32 = 1.0e-3;

#[test]
fn resting_drape_matches_skinned_mesh() {
    let sheet = Sheet::new(7, 9, 0.03, PieceKind::Sheet);
    let placement =
        Mat4::from_rotation_translation(Quat::from_rotation_z(0.4), Vec3::new(0.5, 1.0, -0.2));
    let bent = Transform {
        translation: Vec3::new(0.0, 0.1, 0.05),
        rotation: Quat::from_rotation_x(0.7) * Quat::from_rotation_y(-0.3),
        scale: Vec3::ONE,
    };
    let mut failures = Vec::new();
    for (case, pose) in [("placed", Transform::IDENTITY), ("posed", bent)] {
        let mut cloth = crate::support::cloth(Cloth::builder().gravity(Vec3::ZERO));
        let figure = cloth
            .add_styled_figure(sheet.asset.clone(), [crate::support::style()])
            .expect("a figure");
        let mut instance = sheet.instance();
        instance.set_transform(placement);
        instance.pose_mut().set_local(NodeId(0), pose);
        instance.refresh();
        for frame in 0..20 {
            crate::support::step(&mut cloth, figure, &instance, frame);
        }
        let skinned = placement * pose.to_matrix();
        let drapes = cloth.drapes(figure).expect("drapes");
        assert_eq!(drapes.len(), 1);
        assert_eq!(drapes[0].node, NodeId(0));
        let draped = crate::support::draped(&drapes[0]);
        let normal = skinned.transform_vector3(Vec3::Z).normalize();
        let tangent = skinned.transform_vector3(Vec3::X).normalize();
        let mut position_error = 0.0f32;
        let mut direction_error = 0.0f32;
        for (rest, got) in sheet.rest().iter().zip(&draped) {
            position_error =
                position_error.max(got.position.distance(skinned.transform_point3(*rest)));
            direction_error = direction_error
                .max(got.normal.distance(normal))
                .max(got.tangent.truncate().distance(tangent));
            assert_eq!(got.blend, 1.0);
            assert_eq!(got.tangent.w, 1.0);
        }
        println!(
            "{case}: drape off the skinned mesh by at most {:.4} mm, normals and tangents by {direction_error:.2e}",
            position_error * 1000.0
        );
        if position_error >= POSITION_TOLERANCE || direction_error >= DIRECTION_TOLERANCE {
            failures.push(format!(
                "{case}: {:.4} mm, {direction_error:.2e}",
                position_error * 1000.0
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "a force-free sheet does not rest in its skinned shape: {failures:?}"
    );
}
