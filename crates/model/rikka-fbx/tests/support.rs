use std::sync::Arc;

use rikka_fbx::{FbxExporter, FbxImporter};
use rikka_model_core::{Export, ExportOptions, Import, MemorySink, Model, Registry, Sink};

pub(crate) const TEXTURE: &[u8] = include_bytes!("../assets/knight_texture.png");

pub(crate) fn registry() -> Arc<Registry> {
    Arc::new(
        Registry::new()
            .with_importer(FbxImporter)
            .with_exporter(FbxExporter::binary())
            .with_exporter(FbxExporter::text()),
    )
}

pub(crate) fn read(name: &str, bytes: Vec<u8>) -> Model {
    Import::named_bytes(name, bytes, registry())
        .run()
        .expect("the document is read")
}

pub(crate) fn exported(model: &Model, exporter: FbxExporter) -> Vec<u8> {
    let sink = Arc::new(MemorySink::new());
    let exported = Export::with_exporter(model, Arc::new(exporter))
        .options(ExportOptions::new().embed_resources(true))
        .sink(Arc::clone(&sink) as Arc<dyn Sink>)
        .to_bytes("written.fbx")
        .expect("the model is written");
    assert!(exported.warnings.is_empty(), "{:?}", exported.warnings);
    exported.bytes
}

pub(crate) fn written(model: &Model) -> Model {
    read("written.fbx", exported(model, FbxExporter::binary()))
}
