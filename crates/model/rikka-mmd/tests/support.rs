use std::sync::{Arc, LazyLock};

use rikka_mmd::{PmxExporter, PmxImporter, VmdExporter, VmdImporter};
use rikka_model_core::glam::Vec3;
use rikka_model_core::{
    Export, ExportOptions, Import, Instance, MemoryResolver, MemorySink, Model, Registry, Sink,
};

pub(crate) const MIKU: &[u8] = include_bytes!("../assets/mmd/miku.pmx");
pub(crate) const MOTION: &[u8] = include_bytes!("../assets/mmd/motion.vmd");

pub(crate) const TEXTURES: [(&str, &[u8]); 10] = [
    ("tex/skin.png", include_bytes!("../assets/mmd/tex/skin.png")),
    ("tex/eye.png", include_bytes!("../assets/mmd/tex/eye.png")),
    ("tex/hair.png", include_bytes!("../assets/mmd/tex/hair.png")),
    (
        "tex/other.png",
        include_bytes!("../assets/mmd/tex/other.png"),
    ),
    ("tex/B.png", include_bytes!("../assets/mmd/tex/B.png")),
    ("spa/hair.png", include_bytes!("../assets/mmd/spa/hair.png")),
    (
        "toon/skin.png",
        include_bytes!("../assets/mmd/toon/skin.png"),
    ),
    (
        "toon/hair.png",
        include_bytes!("../assets/mmd/toon/hair.png"),
    ),
    ("toon/B.png", include_bytes!("../assets/mmd/toon/B.png")),
    ("toon/W.png", include_bytes!("../assets/mmd/toon/W.png")),
];

static BESIDE: LazyLock<Arc<MemoryResolver>> = LazyLock::new(|| {
    let mut resolver = MemoryResolver::new();
    for (path, bytes) in TEXTURES {
        resolver.insert(path, bytes.to_vec());
    }
    Arc::new(resolver)
});

pub(crate) fn registry() -> Arc<Registry> {
    Arc::new(
        Registry::new()
            .with_importer(PmxImporter)
            .with_importer(VmdImporter)
            .with_exporter(PmxExporter)
            .with_exporter(VmdExporter),
    )
}

pub(crate) fn beside() -> Arc<MemoryResolver> {
    Arc::clone(&BESIDE)
}

pub(crate) fn miku() -> Model {
    Import::named_bytes("miku.pmx", MIKU.to_vec(), registry())
        .resolver(beside())
        .run()
        .expect("the sample model is read")
}

pub(crate) fn motion() -> Model {
    Import::named_bytes("motion.vmd", MOTION.to_vec(), registry())
        .run()
        .expect("the sample motion is read")
}

pub(crate) fn written(model: &Model, name: &str) -> Model {
    let sink = Arc::new(MemorySink::new());
    let exported = Export::new(model, registry())
        .options(ExportOptions::new())
        .sink(Arc::clone(&sink) as Arc<dyn Sink>)
        .to_bytes(name)
        .expect("the model is written");
    assert!(exported.warnings.is_empty(), "{:?}", exported.warnings);
    Import::named_bytes(name, exported.bytes, registry())
        .resolver(beside())
        .run()
        .expect("the written model is read again")
}

pub(crate) fn place(model: &Model, instance: &Instance, bone: &str) -> Vec3 {
    let node = model.find_node(bone).expect("a standard bone");
    instance.world(node).w_axis.truncate()
}
