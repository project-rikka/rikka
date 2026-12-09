use std::sync::Arc;

use rikka_model_core::glam::{Mat4, Quat, Vec3};
use rikka_model_core::{Instance, Model, ModelBuilder, Node, NodeId, Transform};

fn chain() -> (Model, NodeId, NodeId, NodeId) {
    let mut builder = ModelBuilder::new();
    let root = builder.add_node(Node::new("root").transform(Transform::from_translation(Vec3::Y)));
    let mut arm = Node::new("arm").transform(Transform::from_translation(Vec3::X));
    arm.parent = Some(root);
    let arm = builder.add_node(arm);
    let mut hand = Node::new("hand").transform(Transform::from_translation(Vec3::X));
    hand.parent = Some(arm);
    let hand = builder.add_node(hand);
    let model = builder.finish().expect("a three-node chain is a model");
    (model, root, arm, hand)
}

fn close(one: Mat4, two: Mat4) -> bool {
    one.abs_diff_eq(two, 1e-5)
}

#[test]
fn replaced_parent_world_carries_the_node_and_its_descendants() {
    let (model, _, arm, hand) = chain();
    let mut instance = Instance::new(Arc::new(model));
    let rest_hand = instance.world(hand);

    let carrier =
        Mat4::from_rotation_translation(Quat::from_rotation_z(1.0), Vec3::new(0.0, 0.0, 5.0));
    instance.pose_mut().set_parent_world(arm, Some(carrier));
    instance.refresh();

    let arm_local = Mat4::from_translation(Vec3::X);
    assert!(close(instance.world(arm), carrier * arm_local));
    assert!(close(instance.world(hand), carrier * arm_local * arm_local));

    let model = Arc::clone(instance.model());
    instance.pose_mut().reset(&model);
    instance.refresh();
    assert!(close(instance.world(hand), rest_hand));
}

#[test]
fn a_root_takes_its_replaced_parent_world() {
    let (model, root, _, hand) = chain();
    let mut instance = Instance::new(Arc::new(model));
    let lift = Mat4::from_translation(Vec3::new(0.0, 3.0, 0.0));
    instance.pose_mut().set_parent_world(root, Some(lift));
    instance.refresh();
    assert!(close(
        instance.world(hand),
        Mat4::from_translation(Vec3::new(2.0, 4.0, 0.0))
    ));
    assert_eq!(instance.pose().parent_world(root), Some(lift));

    instance.pose_mut().clear_parent_worlds();
    instance.refresh();
    assert!(close(
        instance.world(hand),
        Mat4::from_translation(Vec3::new(2.0, 1.0, 0.0))
    ));
}
