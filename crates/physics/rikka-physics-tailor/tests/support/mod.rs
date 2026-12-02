use rikka_humanoid::Anatomy;
use rikka_mmd::PmxImporter;
use rikka_model_core::{Import, Model, Registry};
use rikka_physics_tailor::{Budget, ClothAsset, ClothSettings};
use rikka_vrm::VrmImporter;
use std::sync::{Arc, OnceLock};

const MIKU: &[u8] = include_bytes!("../../../../model/rikka-mmd/assets/mmd/miku.pmx");

pub(crate) fn read(bytes: &[u8], name: &str) -> Model {
    Import::named_bytes(
        name,
        bytes.to_vec(),
        Arc::new(
            Registry::new()
                .with_importer(PmxImporter)
                .with_importer(VrmImporter),
        ),
    )
    .run()
    .unwrap_or_else(|error| panic!("{name} cannot be read: {error}"))
}

pub(crate) fn miku() -> &'static Model {
    static MODEL: OnceLock<Model> = OnceLock::new();
    MODEL.get_or_init(|| read(MIKU, "miku.pmx"))
}

pub(crate) fn miku_asset() -> &'static ClothAsset {
    static ASSET: OnceLock<ClothAsset> = OnceLock::new();
    ASSET.get_or_init(|| build_asset(miku()))
}

pub(crate) fn build_asset(model: &Model) -> ClothAsset {
    ClothAsset::build(
        model,
        &Anatomy::recognize(model),
        &ClothSettings::new(),
        Budget::default(),
    )
    .expect("sample builds a cloth asset")
}
