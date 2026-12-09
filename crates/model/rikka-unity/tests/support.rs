use std::fmt::Write;
use std::fs::{self, File};
use std::path::Path;

use flate2::Compression;
use flate2::write::GzEncoder;
use rikka_model::glam::{Vec2, Vec3};
use rikka_model::{
    CoordinateSystem, Export, ExportOptions, Material, MaterialId, Mesh, Model, ModelBuilder,
    MorphTarget, Node, Submesh, TextureId, Transform, Vertices, registry,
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

const HUMAN: &[(&str, &str)] = &[
    ("Hips", "Hips"),
    ("Spine", "Spine"),
    ("Head", "Head"),
    ("LeftUpperArm", "LeftUpperArm"),
    ("LeftLowerArm", "LeftLowerArm"),
    ("LeftHand", "LeftHand"),
    ("RightUpperArm", "RightUpperArm"),
    ("RightLowerArm", "RightLowerArm"),
    ("RightHand", "RightHand"),
    ("LeftUpperLeg", "LeftUpperLeg"),
    ("LeftLowerLeg", "LeftLowerLeg"),
    ("LeftFoot", "LeftFoot"),
    ("RightUpperLeg", "RightUpperLeg"),
    ("RightLowerLeg", "RightLowerLeg"),
    ("RightFoot", "RightFoot"),
    ("Thumb", "Left Thumb Proximal"),
];

const SKELETON: &[(&str, &str, [f32; 3])] = &[
    ("Hips", "", [0.0, 1.0, 0.0]),
    ("Spine", "Hips", [0.0, 0.2, 0.0]),
    ("Head", "Spine", [0.0, 0.5, 0.0]),
    ("Nose", "Head", [0.0, 0.0, 0.1]),
    ("Hair", "Head", [0.0, 0.1, -0.1]),
    ("Lock", "Hair", [0.05, -0.1, 0.0]),
    ("LockEnd", "Lock", [0.0, -0.1, 0.0]),
    ("Bow", "Hair", [-0.05, 0.05, 0.0]),
    ("LeftUpperArm", "Spine", [0.2, 0.4, 0.0]),
    ("LeftLowerArm", "LeftUpperArm", [0.25, 0.0, 0.0]),
    ("LeftHand", "LeftLowerArm", [0.25, 0.0, 0.0]),
    ("Thumb", "LeftHand", [0.03, 0.0, 0.03]),
    ("LeftTwist", "LeftLowerArm", [0.2, 0.0, 0.0]),
    ("RightUpperArm", "Spine", [-0.2, 0.4, 0.0]),
    ("RightLowerArm", "RightUpperArm", [-0.25, 0.0, 0.0]),
    ("RightHand", "RightLowerArm", [-0.25, 0.0, 0.0]),
    ("LeftUpperLeg", "Hips", [0.1, -0.1, 0.0]),
    ("LeftLowerLeg", "LeftUpperLeg", [0.0, -0.4, 0.0]),
    ("LeftFoot", "LeftLowerLeg", [0.0, -0.4, 0.0]),
    ("RightUpperLeg", "Hips", [-0.1, -0.1, 0.0]),
    ("RightLowerLeg", "RightUpperLeg", [0.0, -0.4, 0.0]),
    ("RightFoot", "RightLowerLeg", [0.0, -0.4, 0.0]),
    ("Skirt", "Hips", [0.0, 0.0, 0.1]),
    ("SkirtEnd", "Skirt", [0.0, -0.3, 0.0]),
];

pub(crate) const JACKET_OBJECT: i64 = -9_048_794_901_157_447_202;
pub(crate) const BODY_RENDERER: i64 = 1_630_794_972_795_428_178;
pub(crate) const SKIRT_OBJECT: i64 = 5_162_983_022_551_646_361;
pub(crate) const HAIR_OBJECT: i64 = -6_535_597_447_652_711_541;
pub(crate) const BOW_TRANSFORM: i64 = 5_868_351_134_191_405_178;
pub(crate) const TWIST_OBJECT: i64 = -4_435_729_955_307_064_712;
pub(crate) const HAND_TRANSFORM: i64 = -7_230_248_943_743_112_755;

pub(crate) fn humanoid(coordinates: CoordinateSystem) -> Vec<u8> {
    let mut builder = ModelBuilder::new();
    for (name, parent, offset) in SKELETON {
        let node = builder.add_node(
            Node::new(*name).transform(Transform::from_translation(Vec3::from_array(*offset))),
        );
        if let Some(parent) = builder.model_mut().find_node(parent) {
            builder.attach(parent, node);
        }
    }
    for (name, shapes) in [("Body", &["Shrink"][..]), ("Jacket", &[])] {
        let material = builder.add_material(Material::new(name));
        let mut vertices = Vertices::default();
        vertices.positions.extend([Vec3::ZERO, Vec3::X, Vec3::Y]);
        vertices.normals.extend([Vec3::Z; 3]);
        vertices.uvs.extend([Vec2::ZERO, Vec2::X, Vec2::Y]);
        let mesh = builder.add_mesh(Mesh {
            vertices,
            indices: vec![0, 1, 2],
            submeshes: vec![Submesh {
                first_index: 0,
                index_count: 3,
                material: Some(material),
                ..Submesh::default()
            }],
            morph_targets: shapes
                .iter()
                .map(|shape| {
                    let mut target = MorphTarget::new(*shape);
                    target.push(0, Vec3::NEG_Z, None);
                    target
                })
                .collect(),
            ..Mesh::new(name)
        });
        builder.add_node(Node::new(name).mesh(mesh));
    }
    let model = builder.finish().expect("the humanoid is valid");
    Export::new(&model, registry())
        .options(ExportOptions::new().coordinates(coordinates))
        .to_bytes("humanoid.fbx")
        .expect("the humanoid is written")
        .bytes
}

pub(crate) fn humanoid_meta(guid: &str) -> String {
    let mut meta = format!(
        "fileFormatVersion: 2\nguid: {guid}\nModelImporter:\n  serializedVersion: 22200\n  externalObjects: {{}}\n  humanDescription:\n    serializedVersion: 3\n    human:\n"
    );
    for (bone, human) in HUMAN {
        write!(
            meta,
            "    - boneName: {bone}\n      humanName: {human}\n      limit:\n        modified: 0\n"
        )
        .expect("bone is written");
    }
    meta.push_str("    skeleton: []\n    armTwist: 0.5\n  animationType: 3\n");
    meta
}

pub(crate) struct Outfit<'a> {
    pub(crate) model: &'a str,
    pub(crate) hidden: &'a [i64],
    pub(crate) shapes: &'a [(i64, usize, f32)],
}

pub(crate) fn prefab(outfit: &Outfit<'_>) -> Vec<u8> {
    let model = outfit.model;
    let mut text = String::from(
        "\u{feff}%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!1001 &100\nPrefabInstance:\n  m_ObjectHideFlags: 0\n  m_Modification:\n    m_TransformParent: {fileID: 0}\n    m_Modifications:\n",
    );
    let mut change = |target: i64, property: &str, value: f32| {
        write!(
            text,
            "    - target: {{fileID: {target}, guid: {model},\n        type: 3}}\n      propertyPath: {property}\n      value: {value}\n      objectReference: {{fileID: 0}}\n"
        )
        .expect("change is written");
    };
    change(919_132_149_155_446_097, "m_Name", 0.0);
    for hidden in outfit.hidden {
        change(*hidden, "m_IsActive", 0.0);
    }
    for (renderer, index, weight) in outfit.shapes {
        change(
            *renderer,
            &format!("m_BlendShapeWeights.Array.data[{index}]"),
            *weight,
        );
    }
    write!(
        text,
        "    m_RemovedComponents: []\n    m_RemovedGameObjects: []\n  m_SourcePrefab: {{fileID: 100100000, guid: {model}, type: 3}}\n"
    )
    .expect("instance is written");
    for (id, class, name, origin) in [
        (201, 1, "GameObject", HAIR_OBJECT),
        (202, 4, "Transform", BOW_TRANSFORM),
        (203, 1, "GameObject", SKIRT_OBJECT),
        (204, 1, "GameObject", TWIST_OBJECT),
        (205, 4, "Transform", HAND_TRANSFORM),
    ] {
        write!(
            text,
            "--- !u!{class} &{id} stripped\n{name}:\n  m_CorrespondingSourceObject: {{fileID: {origin}, guid: {model},\n    type: 3}}\n  m_PrefabInstance: {{fileID: 100}}\n"
        )
        .expect("object is written");
    }
    for (id, owner, ignored) in [(301, 201, "\n  - {fileID: 202}"), (302, 203, " []")] {
        write!(
            text,
            "--- !u!114 &{id}\nMonoBehaviour:\n  m_GameObject: {{fileID: {owner}}}\n  m_Enabled: 1\n  m_Script: {{fileID: 1661641543, guid: 2a2c05204084d904aa4945ccff20d8e5, type: 3}}\n  rootTransform: {{fileID: 0}}\n  ignoreTransforms:{ignored}\n  multiChildType: 0\n  pull: 0.2\n  spring: 0.2\n"
        )
        .expect("bone is written");
    }
    text.push_str(
        "--- !u!114 &303\nMonoBehaviour:\n  m_GameObject: {fileID: 204}\n  m_Enabled: 1\n  m_Script: {fileID: 1788371120, guid: 58e2f01a24261a14cb82e6d3399e8b16, type: 3}\n  IsActive: 1\n  GlobalWeight: 0.5\n  TargetTransform: {fileID: 0}\n  AffectsRotationX: 1\n  AffectsRotationY: 0\n  AffectsRotationZ: 0\n  Sources:\n    source0:\n      SourceTransform: {fileID: 205}\n      Weight: 1\n    source1:\n      SourceTransform: {fileID: 0}\n      Weight: 0\n",
    );
    text.into_bytes()
}
