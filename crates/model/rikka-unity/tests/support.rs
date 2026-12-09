use std::fmt::Write;
use std::fs::{self, File};
use std::path::Path;

use flate2::Compression;
use flate2::write::GzEncoder;
use rikka_model::glam::{Vec2, Vec3};
use rikka_model::{
    Export, Material, MaterialId, Mesh, Model, ModelBuilder, Node, Submesh, TextureId, Vertices,
    registry,
};

pub(crate) const LILTOON: &str = "df12117ecd77c31469c224178886498e";
pub(crate) const LILTOON_OUTLINE: &str = "efa77a80ca0344749b4f19fdd5891cbe";
pub(crate) const LILTOON_TRANSPARENT: &str = "165365ab7100a044ca85fc8c33548a62";

pub(crate) fn avatar(materials: &[&str]) -> Vec<u8> {
    let mut builder = ModelBuilder::new();
    let mut vertices = Vertices::default();
    let mut indices = Vec::new();
    let mut submeshes = Vec::new();
    for (place, name) in materials.iter().enumerate() {
        let material = builder.add_material(Material::new(*name));
        let offset = Vec3::X * place as f32 * 2.0;
        let first = vertices.positions.len() as u32;
        vertices
            .positions
            .extend([Vec3::ZERO, Vec3::X, Vec3::Y].map(|corner| corner + offset));
        vertices.normals.extend([Vec3::Z; 3]);
        vertices.uvs.extend([Vec2::ZERO, Vec2::X, Vec2::Y]);
        submeshes.push(Submesh {
            first_index: indices.len() as u32,
            index_count: 3,
            material: Some(material),
            ..Submesh::default()
        });
        indices.extend([first, first + 1, first + 2]);
    }
    let mesh = builder.add_mesh(Mesh {
        vertices,
        indices,
        submeshes,
        ..Mesh::new("body")
    });
    builder.add_node(Node::new("avatar").mesh(mesh));
    let model = builder.finish().expect("the avatar is valid");
    Export::new(&model, registry())
        .to_bytes("avatar.fbx")
        .expect("the avatar is written")
        .bytes
}

pub(crate) fn place(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().expect("the path has a folder")).expect("folder is made");
    fs::write(path, bytes).expect("file is written");
}

pub(crate) struct Asset {
    pub(crate) guid: &'static str,
    pub(crate) path: &'static str,
    pub(crate) bytes: Vec<u8>,
    pub(crate) meta: String,
}

pub(crate) fn package(file: &Path, assets: &[Asset]) {
    let encoder = GzEncoder::new(
        File::create(file).expect("package is created"),
        Compression::fast(),
    );
    let mut builder = tar::Builder::new(encoder);
    for asset in assets {
        for (part, bytes) in [
            ("asset", asset.bytes.as_slice()),
            ("asset.meta", asset.meta.as_bytes()),
            ("pathname", asset.path.as_bytes()),
        ] {
            let mut header = tar::Header::new_gnu();
            header.set_size(bytes.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            builder
                .append_data(&mut header, format!("{}/{part}", asset.guid), bytes)
                .expect("entry is packed");
        }
    }
    builder
        .into_inner()
        .expect("package is finished")
        .finish()
        .expect("package is compressed");
}

pub(crate) fn project(root: &Path, assets: &[Asset]) {
    for asset in assets {
        let path = root.join(asset.path);
        place(&path, &asset.bytes);
        place(
            &root.join(format!("{}.meta", asset.path)),
            asset.meta.as_bytes(),
        );
    }
}

pub(crate) fn model_meta(guid: &str, remaps: &[(&str, &str)]) -> String {
    let mut meta = format!(
        "fileFormatVersion: 2\nguid: {guid}\nModelImporter:\n  serializedVersion: 22200\n  externalObjects:\n"
    );
    for (name, material) in remaps {
        write!(
            meta,
            "  - first:\n      type: UnityEngine:Material\n      assembly: UnityEngine.CoreModule\n      name: {name}\n    second: {{fileID: 2100000, guid: {material}, type: 2}}\n"
        )
        .expect("remap is written");
    }
    meta.push_str("  materials:\n    materialImportMode: 1\n");
    meta
}

pub(crate) fn texture_meta(guid: &str) -> String {
    format!(
        "fileFormatVersion: 2\nguid: {guid}\nTextureImporter:\n  textureSettings:\n    serializedVersion: 2\n    filterMode: 0\n    wrapU: 1\n    wrapV: 1\n"
    )
}

pub(crate) fn plain_meta(guid: &str) -> String {
    format!(
        "fileFormatVersion: 2\nguid: {guid}\nNativeFormatImporter:\n  mainObjectFileID: 2100000\n"
    )
}

pub(crate) fn lil_toon(name: &str, shader: &str, texture: &str, queue: i32) -> Vec<u8> {
    format!(
        "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!21 &2100000
Material:
  serializedVersion: 8
  m_Name: {name}
  m_Shader: {{fileID: 4800000, guid: {shader}, type: 3}}
  m_ValidKeywords: []
  m_InvalidKeywords: []
  m_CustomRenderQueue: {queue}
  stringTagMap: {{}}
  m_SavedProperties:
    serializedVersion: 3
    m_TexEnvs:
    - _BumpMap:
        m_Texture: {{fileID: 0}}
        m_Scale: {{x: 1, y: 1}}
        m_Offset: {{x: 0, y: 0}}
    - _MainTex:
        m_Texture: {{fileID: 2800000, guid: {texture}, type: 3}}
        m_Scale: {{x: 1, y: 1}}
        m_Offset: {{x: 0, y: 0}}
    m_Ints: []
    m_Floats:
    - _Cull: 2
    - _Cutoff: 0.5
    - _OutlineWidth: 0.08
    - _ShadowBorder: 0.5
    - _ShadowBlur: 0.1
    - _ShadowStrength: 1
    - _UseShadow: 1
    - _ZWrite: 1
    - _lilToonVersion: 45
    m_Colors:
    - _Color: {{r: 1, g: 1, b: 1, a: 1}}
    - _OutlineColor: {{r: 0, g: 0, b: 0, a: 1}}
    - _ShadowColor: {{r: 1, g: 1, b: 1, a: 1}}
  m_BuildTextureStacks: []
"
    )
    .into_bytes()
}

pub(crate) fn texture_bytes(model: &Model, texture: Option<TextureId>) -> Option<&[u8]> {
    let texture = model.texture(texture?);
    Some(&model.image(texture.image).bytes)
}

pub(crate) fn material<'a>(model: &'a Model, name: &str) -> &'a Material {
    let index = model
        .materials
        .iter()
        .position(|material| material.name == name)
        .expect("the material exists");
    model.material(MaterialId(index as u32))
}
