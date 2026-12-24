use rikka_model_core::{Import, Pose};
use rikka_test_glb::{glb, split};
use rikka_test_property::Property;

use crate::support::registry;

const FOX: &[u8] = include_bytes!("../assets/fox.glb");

fn read(bytes: Vec<u8>) {
    let Ok(model) = Import::named_bytes("fox.glb", bytes, registry()).run() else {
        return;
    };
    let mut pose = Pose::rest(&model);
    for animation in &model.animations {
        animation.apply(0.1, &mut pose);
    }
}

#[test]
fn damaged_files_never_panic() {
    Property::new()
        .cases(256)
        .check(|source| source.damage(FOX), |damaged| read(damaged.0));
}

#[test]
fn awkward_numbers_never_panic() {
    let (json, binary) = split(FOX);
    Property::new().cases(1024).check(
        |source| source.mutate_numbers(json),
        |json| read(glb(json.as_bytes(), binary)),
    );
}
