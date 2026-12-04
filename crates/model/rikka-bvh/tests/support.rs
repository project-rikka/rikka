use std::sync::Arc;

use rikka_bvh::{BvhExporter, BvhImporter};
use rikka_model_core::glam::{Mat4, Quat, Vec3};
use rikka_model_core::{
    Export, Exported, Import, ImportOptions, Model, NodeId, Pose, Registry, Result, Transform,
};

const DATA: &str = "crates/model/rikka-bvh/tests/data";

const CLOSE: f32 = 1e-4;

const ANGLE: f32 = 1e-4;

pub(crate) fn data(name: &str) -> Vec<u8> {
    std::fs::read(format!("{DATA}/{name}")).expect("the test file is readable")
}

pub(crate) fn registry() -> Arc<Registry> {
    Arc::new(
        Registry::new()
            .with_importer(BvhImporter)
            .with_exporter(BvhExporter),
    )
}

pub(crate) fn read(bytes: Vec<u8>) -> Result<Model> {
    read_with(bytes, ImportOptions::new())
}

pub(crate) fn read_with(bytes: Vec<u8>, options: ImportOptions) -> Result<Model> {
    Import::named_bytes("motion.bvh", bytes, registry())
        .options(options)
        .run()
}

pub(crate) fn write(model: &Model) -> Exported {
    Export::new(model, registry())
        .to_bytes("motion.bvh")
        .expect("the motion is written")
}

pub(crate) fn node(model: &Model, name: &str) -> NodeId {
    let index = model
        .nodes
        .iter()
        .position(|node| node.name == name)
        .unwrap_or_else(|| panic!("no node \"{name}\""));
    NodeId(index as u32)
}

pub(crate) fn posed(model: &Model, time: f32) -> Pose {
    let mut pose = Pose::rest(model);
    if let Some(animation) = model.animations.first() {
        animation.apply(time, &mut pose);
    }
    pose
}

pub(crate) fn world(model: &Model, time: f32) -> Vec<Transform> {
    let pose = posed(model, time);
    let mut world = vec![Mat4::IDENTITY; model.nodes.len()];
    for node in model.order() {
        let parent = model.parent_world(node, &world);
        world[node.index()] = parent * pose.local(node).to_matrix();
    }
    world.into_iter().map(Transform::from_matrix).collect()
}

pub(crate) fn assert_close_vec(actual: Vec3, expected: Vec3, what: &str) {
    assert!(
        (actual - expected).abs().max_element() <= CLOSE * (1.0 + expected.length()),
        "{what}: {actual} != {expected}"
    );
}

pub(crate) fn assert_close_turn(actual: Quat, expected: Quat, what: &str) {
    assert!(
        2.0 * (actual.inverse() * expected).xyz().length() <= ANGLE,
        "{what}: {actual} != {expected}"
    );
}
