use std::sync::Arc;

use rikka_model_core::glam::{Mat4, Quat, Vec3};
use rikka_model_core::{Instance, ModelBuilder, Node, NodeId, Transform};

fn chain() -> (Instance, NodeId, NodeId) {
    let mut builder = ModelBuilder::new();
    let root = builder.add_node(Node::new("root").transform(Transform::from_translation(Vec3::Y)));
    let mut arm = Node::new("arm").transform(Transform::from_translation(Vec3::X));
    arm.parent = Some(root);
    let arm = builder.add_node(arm);
    let mut hand = Node::new("hand").transform(Transform::from_translation(Vec3::X));
    hand.parent = Some(arm);
    let hand = builder.add_node(hand);
    let model = builder.finish().expect("a three-node chain is a model");
    (Instance::new(Arc::new(model)), arm, hand)
}

fn close(one: Mat4, two: Mat4) -> bool {
    one.abs_diff_eq(two, 1e-5)
}

#[test]
fn a_driven_node_takes_its_world_and_carries_its_descendants() {
    let (mut instance, arm, hand) = chain();
    let animated_hand = instance.world(hand);
    let swung =
        Mat4::from_rotation_translation(Quat::from_rotation_z(0.7), Vec3::new(1.0, 1.0, 0.5));

    instance.set_driven(arm, Some(swung));
    instance.refresh();

    assert!(close(instance.world(arm), swung));
    assert!(close(
        instance.world(hand),
        swung * Mat4::from_translation(Vec3::X)
    ));
    assert!(close(
        instance.animated_worlds()[hand.index()],
        animated_hand
    ));
    assert!(instance.is_driven());

    instance.clear_driven();
    instance.refresh();
    assert!(close(instance.world(hand), animated_hand));
    assert!(!instance.is_driven());
}

#[test]
fn a_drive_survives_a_pose_reset() {
    let (mut instance, arm, _) = chain();
    let lifted = Mat4::from_translation(Vec3::new(0.0, 4.0, 0.0));
    instance.set_driven(arm, Some(lifted));
    let model = Arc::clone(instance.model());
    instance.pose_mut().reset(&model);
    instance.refresh();
    assert!(close(instance.world(arm), lifted));
}
