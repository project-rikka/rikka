use std::sync::Arc;

use rikka_model_core::glam::Vec3;
use rikka_model_core::{Import, Instance};
use rikka_test_glb::{glb, split};
use rikka_test_property::{Damaged, Property};
use rikka_vrm::{ExpressionPreset, Expressive, VrmExporter, VrmLegacyExporter};

use crate::support::{avatar, export, registry};

fn read(bytes: Vec<u8>) {
    let Ok(model) = Import::named_bytes("avatar.vrm", bytes, registry()).run() else {
        return;
    };
    let mut instance = Instance::new(Arc::new(model));
    instance.set_expression(ExpressionPreset::Aa, 1.0);
    instance.set_look_at_target(Some(Vec3::ONE));
    instance.advance(0.1);
    instance.refresh();
}

#[test]
fn awkward_numbers_never_panic() {
    let model = avatar();
    let originals = [
        export(&model, VrmExporter).bytes,
        export(&model, VrmLegacyExporter).bytes,
    ];
    let documents = originals.each_ref().map(|glb| split(glb));
    Property::new().cases(96).check(
        |source| {
            let which = source.below(documents.len());
            let json = source.mutate_numbers(documents[which].0);
            (which, Damaged(json.into_bytes()))
        },
        |(which, json)| read(glb(&json.0, documents[which].1)),
    );
}
