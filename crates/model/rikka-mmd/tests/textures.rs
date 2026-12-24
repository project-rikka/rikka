use std::sync::Arc;

use rikka_mmd::{Pmx, PmxExporter, PmxSphereMode, PmxToon};
use rikka_model_core::glam::Vec2;
use rikka_model_core::{Export, Import, MemoryResolver, MemorySink, Model, Sink, TextureId, Wrap};

use crate::support::registry;
use crate::versions::{export, synthetic};

const OWN: &[u8] = b"the model's own";

pub(crate) fn read(edit: impl FnOnce(&mut Pmx), files: &[&str]) -> Model {
    let bytes = export(&synthetic(edit), PmxExporter).expect("the model is written");
    let mut resolver = MemoryResolver::new();
    for file in files {
        resolver.insert(file, OWN.to_vec());
    }
    Import::named_bytes("model.pmx", bytes, registry())
        .resolver(Arc::new(resolver))
        .run()
        .expect("the written model is read")
}

fn picture(model: &Model, texture: Option<TextureId>) -> Option<&[u8]> {
    let texture = model.texture(texture?);
    Some(&model.images[texture.image.index()].bytes)
}

#[test]
fn sub_textures_are_read_at_the_first_additional_uv_set() {
    let model = read(
        |pmx| {
            pmx.materials[0].sphere = Some(0);
            pmx.materials[0].sphere_mode = PmxSphereMode::SubTexture;
        },
        &["tex/skin.png"],
    );
    let textures = &model.materials[0].textures;
    assert_eq!(picture(&model, textures.detail), Some(OWN));
    assert_eq!(textures.matcap, None);
    let uvs = &model.meshes[0].vertices.second_uvs;
    let expected: Vec<Vec2> = (10..14)
        .map(|value| Vec2::splat(value as f32 / 64.0))
        .collect();
    assert_eq!(*uvs, expected);

    let plain = read(|_| {}, &["tex/skin.png"]);
    assert!(plain.meshes[0].vertices.second_uvs.is_empty());
}

#[test]
fn shared_toons_are_the_built_in_ramps_whatever_lies_beside_the_model() {
    for index in 0..10u8 {
        let beside = [format!("toon{:02}.bmp", index + 1), "tex/skin.png".into()];
        let model = read(
            |pmx| pmx.materials[0].toon = PmxToon::Shared(index),
            &beside.each_ref().map(String::as_str),
        );
        let ramp = model.materials[0].textures.shading_ramp;
        let bytes = picture(&model, ramp).expect("a shared toon has a ramp");
        assert!(bytes.starts_with(b"\x89PNG"), "toon {index}");
        let sampler = model.texture(ramp.expect("a ramp")).sampler;
        assert_eq!((sampler.wrap_u, sampler.wrap_v), (Wrap::Clamp, Wrap::Clamp));
        assert!(model.warnings.is_empty(), "{:?}", model.warnings);
    }
    let own = read(
        |pmx| {
            pmx.textures = vec!["toon01.png".to_owned()];
            pmx.materials[0].toon = PmxToon::Shared(0);
        },
        &["toon01.png"],
    );
    let names: Vec<&str> = own.images.iter().map(|image| image.name.as_str()).collect();
    assert_eq!(names, ["toon01.png", "toon01 (2).png"]);

    let beyond = read(
        |pmx| pmx.materials[0].toon = PmxToon::Shared(10),
        &["tex/skin.png"],
    );
    assert_eq!(beyond.materials[0].textures.shading_ramp, None);
}

#[test]
fn textures_above_the_model_are_read_and_written_beside_it() {
    let model = read(
        |pmx| pmx.textures = vec!["..\\shared\\skin.tga\0junk".to_owned()],
        &["../shared/skin.tga"],
    );
    assert!(model.warnings.is_empty(), "{:?}", model.warnings);
    let base = model.materials[0].textures.base_color;
    assert_eq!(picture(&model, base), Some(OWN));

    let sink = Arc::new(MemorySink::new());
    let written = Export::new(&model, registry())
        .sink(Arc::clone(&sink) as Arc<dyn Sink>)
        .to_bytes("moved.pmx")
        .expect("the model is written");
    assert!(written.warnings.is_empty(), "{:?}", written.warnings);
    assert_eq!(sink.names(), ["outside/shared/skin.tga"]);
    let again = Import::named_bytes("moved.pmx", written.bytes, registry())
        .resolver(Arc::new(
            MemoryResolver::new().with_file("outside/shared/skin.tga", OWN.to_vec()),
        ))
        .run()
        .expect("the moved model is read");
    assert_eq!(
        picture(&again, again.materials[0].textures.base_color),
        Some(OWN)
    );
}

#[test]
fn translucent_materials_show_their_backs() {
    for (alpha, shown) in [(1.0, false), (0.5, true)] {
        let model = read(
            |pmx| {
                pmx.materials[0].flags.0 = 0;
                pmx.materials[0].diffuse.w = alpha;
            },
            &["tex/skin.png"],
        );
        assert_eq!(model.materials[0].double_sided, shown, "alpha {alpha}");
    }
}
