use std::sync::Arc;

use animator_geometry::{Filter, PosedMesh, RestPose, Snapshot};
use rikka_model_core::glam::{Mat4, Quat, Vec3};
use rikka_model_core::{Instance, MaterialId, NodeId, Transform};

use crate::support::{bent_strip, quads};

#[test]
fn placed_instances_pose_their_points_in_world_space() {
    let mut instance = Instance::new(Arc::new(quads(&["front"], &[0.0])));
    instance.set_transform(Mat4::from_translation(Vec3::new(2.0, 0.0, -1.0)));
    instance.refresh();
    let posed = PosedMesh::new(&instance, Filter::All);
    assert_eq!(posed.len(), 4);
    assert_eq!(posed.points()[2], Vec3::new(2.5, 1.0, -1.0));
    assert_eq!(posed.triangles().len(), 2);
    assert_eq!(posed.sources()[3], (NodeId(0), 3));
    assert_eq!(PosedMesh::new(&Snapshot::of(&instance), Filter::All), posed);
}

#[test]
fn filters_keep_only_the_wanted_materials() {
    let model = quads(&["front", "back"], &[0.0, -0.2]);
    let rest = RestPose::new(&model);
    let only = PosedMesh::new(&rest, Filter::Only(MaterialId(1)));
    assert!(
        only.triangles()
            .iter()
            .all(|triangle| triangle.material == Some(MaterialId(1)))
    );
    assert_eq!(only.triangles().len(), 2);
    let hidden = [MaterialId(0)];
    let except = PosedMesh::new(&rest, Filter::Except(&hidden));
    assert_eq!(except.triangles(), only.triangles());
}

#[test]
fn skinned_vertices_follow_their_joints() {
    let model = Arc::new(bent_strip());
    let rest = PosedMesh::new(&RestPose::new(&model), Filter::All);
    assert!(rest.points()[2].distance(Vec3::new(0.1, 2.0, 0.0)) < 1e-5);
    let mut instance = Instance::new(Arc::clone(&model));
    instance.pose_mut().set_local(
        NodeId(1),
        Transform {
            translation: Vec3::new(0.0, 1.0, 0.0),
            rotation: Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
            scale: Vec3::ONE,
        },
    );
    instance.refresh();
    let bent = PosedMesh::new(&instance, Filter::All);
    assert!(bent.points()[0].distance(Vec3::new(-0.1, 0.0, 0.0)) < 1e-5);
    assert!(
        bent.points()[2].distance(Vec3::new(-1.0, 1.1, 0.0)) < 1e-4,
        "{}",
        bent.points()[2]
    );
}
