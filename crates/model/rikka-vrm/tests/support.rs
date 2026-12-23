use std::sync::Arc;

use rikka_gltf::{GltfExporter, GltfImporter};
use rikka_model_core::glam::{Mat4, Vec3};
use rikka_model_core::{
    Export, ExportOptions, Exported, Exporter, Import, Material, Model, Registry, Shading, Toon,
    Warning,
};
use rikka_vrm::{Vrm, VrmExporter, VrmImporter};

pub(crate) const AVATAR: &[u8] = include_bytes!("../assets/avatar.vrm");

const CLOSE: f32 = 1e-4;

pub(crate) fn registry() -> Arc<Registry> {
    Arc::new(
        Registry::new()
            .with_importer(VrmImporter)
            .with_importer(GltfImporter)
            .with_exporter(VrmExporter)
            .with_exporter(GltfExporter::text()),
    )
}

pub(crate) fn vrm(model: &Model) -> &Vrm {
    model.extensions.get::<Vrm>().expect("a VRM")
}

pub(crate) fn export(model: &Model, exporter: impl Exporter) -> Exported {
    Export::with_exporter(model, Arc::new(exporter))
        .options(ExportOptions::new().embed_resources(true))
        .to_bytes("avatar.vrm")
        .expect("the avatar is written")
}

pub(crate) fn import(bytes: Vec<u8>) -> Model {
    Import::named_bytes("avatar.vrm", bytes, registry())
        .run()
        .expect("the written avatar is read")
}

pub(crate) fn document(glb: &[u8]) -> serde_json::Value {
    let length = u32::from_le_bytes(glb[12..16].try_into().expect("a chunk length")) as usize;
    serde_json::from_slice(&glb[20..20 + length]).expect("a JSON chunk")
}

pub(crate) fn avatar() -> Model {
    import(AVATAR.to_vec())
}

pub(crate) fn close(one: f32, other: f32) -> bool {
    (one - other).abs() <= CLOSE * one.abs().max(other.abs()).max(1.0)
}

pub(crate) fn close_vec(one: Vec3, other: Vec3) -> bool {
    (0..3).all(|axis| close(one[axis], other[axis]))
}

pub(crate) fn assert_materials_close(before: &[Material], after: &[Material]) {
    assert_eq!(before.len(), after.len());
    for (one, other) in before.iter().zip(after) {
        let name = &one.name;
        assert_eq!(one.name, other.name);
        assert_eq!(one.alpha, other.alpha, "{name}: alpha");
        assert_eq!(one.double_sided, other.double_sided, "{name}: culling");
        assert!(
            (0..4).all(|channel| close(one.base_color[channel], other.base_color[channel])),
            "{name}: base colour {} {}",
            one.base_color,
            other.base_color
        );
        assert!(close_vec(one.emissive, other.emissive), "{name}: emission");
        assert!(
            close(one.uv_transform.offset.x, other.uv_transform.offset.x)
                && close(one.uv_transform.offset.y, other.uv_transform.offset.y)
                && close(one.uv_transform.scale.x, other.uv_transform.scale.x)
                && close(one.uv_transform.scale.y, other.uv_transform.scale.y),
            "{name}: texture placement"
        );
        let (one_textures, other_textures) = (&one.textures, &other.textures);
        assert_eq!(one_textures.base_color, other_textures.base_color, "{name}");
        assert_eq!(one_textures.normal, other_textures.normal, "{name}");
        assert_eq!(one_textures.emissive, other_textures.emissive, "{name}");
        assert_eq!(one_textures.shade, other_textures.shade, "{name}");
        assert_eq!(one_textures.matcap, other_textures.matcap, "{name}");
        assert_eq!(one_textures.rim, other_textures.rim, "{name}");
        assert_eq!(
            one_textures.outline_width, other_textures.outline_width,
            "{name}"
        );
        assert_eq!(
            one_textures.uv_animation_mask, other_textures.uv_animation_mask,
            "{name}"
        );
        match (one.shading, other.shading) {
            (Shading::Toon(one_toon), Shading::Toon(other_toon)) => {
                assert_toon_close(name, &one_toon, &other_toon, one_textures.matcap.is_some());
            }
            (Shading::Pbr(one_pbr), Shading::Pbr(other_pbr)) => {
                assert_eq!(one_pbr, other_pbr, "{name}: surface");
            }
            (Shading::Unlit(one_unlit), Shading::Unlit(other_unlit)) => {
                assert_eq!(one_unlit, other_unlit, "{name}: unlit");
            }
            _ => panic!("{name}: shading model changed"),
        }
    }
}

pub(crate) fn assert_toon_close(name: &str, one: &Toon, other: &Toon, matcap: bool) {
    let pairs = [
        ("shading shift", one.shading_shift, other.shading_shift),
        ("shading toony", one.shading_toony, other.shading_toony),
        (
            "gi equalization",
            one.gi_equalization,
            other.gi_equalization,
        ),
        ("normal scale", one.normal_scale, other.normal_scale),
        (
            "rim fresnel",
            one.rim_fresnel_power,
            other.rim_fresnel_power,
        ),
        ("rim lift", one.rim_lift, other.rim_lift),
        ("rim mix", one.rim_lighting_mix, other.rim_lighting_mix),
        (
            "outline width",
            one.outline.width.width(),
            other.outline.width.width(),
        ),
        (
            "outline mix",
            one.outline.lighting_mix,
            other.outline.lighting_mix,
        ),
        ("scroll x", one.scroll.x, other.scroll.x),
        ("scroll y", one.scroll.y, other.scroll.y),
        ("spin", one.spin, other.spin),
    ];
    for (what, one_value, other_value) in pairs {
        assert!(
            close(one_value, other_value),
            "{name}: {what} {one_value} {other_value}"
        );
    }
    assert!(
        close_vec(one.shade_color, other.shade_color),
        "{name}: shade"
    );
    assert!(close_vec(one.rim_color, other.rim_color), "{name}: rim");
    assert!(
        close_vec(one.outline.color, other.outline.color),
        "{name}: outline colour"
    );
    if matcap {
        assert!(
            close_vec(one.matcap_color, other.matcap_color),
            "{name}: matcap"
        );
    }
    assert_eq!(
        std::mem::discriminant(&one.outline.width),
        std::mem::discriminant(&other.outline.width),
        "{name}: outline mode"
    );
    assert_eq!(
        one.transparent_depth_write, other.transparent_depth_write,
        "{name}"
    );
    assert_eq!(one.render_order, other.render_order, "{name}: render order");
}

pub(crate) fn placed_vertices(model: &Model) -> Vec<Vec3> {
    let world = model.world_transforms();
    let mut placed = Vec::new();
    for (index, node) in model.nodes.iter().enumerate() {
        let Some(mesh) = node.mesh else {
            continue;
        };
        let vertices = &model.mesh(mesh).vertices;
        match node.skin {
            Some(skin) => {
                let skin = model.skin(skin);
                let joints: Vec<Mat4> = skin
                    .joints
                    .iter()
                    .zip(&skin.inverse_bind)
                    .map(|(joint, bind)| world[joint.index()] * *bind)
                    .collect();
                for (vertex, position) in vertices.positions.iter().enumerate() {
                    let influences = vertices.joints[vertex];
                    let weights = vertices.weights[vertex];
                    let skinned: Vec3 = (0..4)
                        .map(|slot| {
                            joints[influences[slot] as usize].transform_point3(*position)
                                * weights[slot]
                        })
                        .sum();
                    placed.push(skinned);
                }
            }
            None => placed.extend(
                vertices
                    .positions
                    .iter()
                    .map(|position| world[index].transform_point3(*position)),
            ),
        }
    }
    placed
}

pub(crate) fn has_warning(warnings: &[Warning], fragment: &str) -> bool {
    warnings
        .iter()
        .any(|warning| warning.to_string().contains(fragment))
}
