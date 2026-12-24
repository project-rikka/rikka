use rikka_fbx::FbxExporter;
use rikka_model_core::{Import, Pose};
use rikka_test_property::Property;

use crate::support::{exported, read, registry};

const POLYGONS: &[u8] = include_bytes!("../assets/polygons.fbx");

fn import(bytes: Vec<u8>) {
    let Ok(model) = Import::named_bytes("damaged.fbx", bytes, registry()).run() else {
        return;
    };
    let mut pose = Pose::rest(&model);
    for animation in &model.animations {
        animation.apply(0.1, &mut pose);
    }
}

#[test]
fn damaged_binary_documents_never_panic() {
    Property::new().cases(512).check(
        |source| source.damage(POLYGONS),
        |damaged| import(damaged.0),
    );
}

#[test]
fn damaged_text_documents_never_panic() {
    let model = read("polygons.fbx", POLYGONS.to_vec());
    let text = String::from_utf8(exported(&model, FbxExporter::text())).unwrap();
    Property::new().cases(512).check(
        |source| source.damage_text(&text),
        |damaged| import(damaged.0),
    );
}
