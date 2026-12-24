use std::sync::Arc;

use rikka_mmd::Vpd;
use rikka_model_core::{CoordinateSystem, Import, Instance, Pose};
use rikka_test_property::Property;

use crate::pose::MMD_POSE;
use crate::support::{MIKU, MOTION, registry};

fn read(name: &str, bytes: Vec<u8>) {
    let Ok(model) = Import::named_bytes(name, bytes, registry()).run() else {
        return;
    };
    let mut pose = Pose::rest(&model);
    for animation in &model.animations {
        animation.apply(0.1, &mut pose);
    }
    let mut instance = Instance::new(Arc::new(model));
    instance.advance(0.1);
    instance.refresh();
}

#[test]
fn damaged_models_never_panic() {
    Property::new().cases(96).check(
        |source| source.damage(MIKU),
        |damaged| read("damaged.pmx", damaged.0),
    );
}

#[test]
fn damaged_motions_never_panic() {
    Property::new().cases(96).check(
        |source| source.damage(MOTION),
        |damaged| read("damaged.vmd", damaged.0),
    );
}

#[test]
fn damaged_poses_never_panic() {
    Property::new().cases(512).check(
        |source| source.damage_text(MMD_POSE),
        |damaged| {
            let _ = Vpd::read(&damaged.0, CoordinateSystem::LEFT_HANDED_Y_UP, 12.5);
        },
    );
}
