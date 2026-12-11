use rikka_model::glam::Vec2;
use rikka_model::{Alpha, Shading, import};

use crate::support::{Asset, avatar, material, model_meta, project, texture_bytes, texture_meta};

const MODEL: &str = "5ef917820f793d84382ee4ff869cc90b";
const SKIN: &str = "ce4718b8a2a7c4845a657fde45c2dce7";
const SKIN_TEXTURE: &str = "44f5e0f4feeb9e64e92b9b036addaf75";
const SKIN_PIXELS: &[u8] = b"\x89PNG\r\n\x1a\nskin";

const LEGACY_STANDARD: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!21 &2100000
Material:
  serializedVersion: 6
  m_Name: Skin
  m_Shader: {fileID: 46, guid: 0000000000000000f000000000000000, type: 0}
  m_ShaderKeywords: _ALPHATEST_ON
  m_CustomRenderQueue: 2450
  m_SavedProperties:
    serializedVersion: 2
    m_TexEnvs:
    - first:
        name: _MainTex
      second:
        m_Texture: {fileID: 2800000, guid: 44f5e0f4feeb9e64e92b9b036addaf75, type: 3}
        m_Scale: {x: 2, y: 1}
        m_Offset: {x: 0, y: 0}
    m_Floats:
    - first:
        name: _Cutoff
      second: 0.25
    - first:
        name: _Glossiness
      second: 0.75
    m_Colors:
    - first:
        name: _Color
      second: {r: 1, g: 1, b: 1, a: 1}
";

#[test]
fn project_materials_dress_model() {
    let folder = tempfile::tempdir().expect("scratch folder");
    project(
        folder.path(),
        &[
            Asset {
                guid: MODEL,
                path: "Assets/Avatar/Avatar.fbx",
                bytes: avatar(&["Body"]),
                meta: model_meta(MODEL, &[("Body", SKIN)]),
            },
            Asset {
                guid: SKIN,
                path: "Assets/Avatar/Materials/Skin.mat",
                bytes: LEGACY_STANDARD.as_bytes().to_vec(),
                meta: format!("fileFormatVersion: 2\nguid: {SKIN}\n"),
            },
            Asset {
                guid: SKIN_TEXTURE,
                path: "Assets/Avatar/Textures/Skin.png",
                bytes: SKIN_PIXELS.to_vec(),
                meta: texture_meta(SKIN_TEXTURE),
            },
        ],
    );

    let model = import(folder.path().join("Assets/Avatar/Avatar.fbx")).expect("the avatar is read");

    let body = material(&model, "Body");
    assert_eq!(
        texture_bytes(&model, body.textures.base_color),
        Some(SKIN_PIXELS)
    );
    assert_eq!(body.alpha, Alpha::Mask { cutoff: 0.25 });
    assert_eq!(body.uv_transform.scale, Vec2::new(2.0, 1.0));
    let Shading::Pbr(pbr) = body.shading else {
        panic!("standard reads as physically based shading");
    };
    assert_eq!((pbr.metallic, pbr.roughness), (0.0, 0.25));
}

#[test]
fn reimport_sees_changed_meta_files() {
    let folder = tempfile::tempdir().expect("scratch folder");
    let skin = |guid: &str| Asset {
        guid: SKIN,
        path: "Assets/Avatar/Materials/Skin.mat",
        bytes: LEGACY_STANDARD.as_bytes().to_vec(),
        meta: format!("fileFormatVersion: 2\nguid: {guid}\n"),
    };
    project(
        folder.path(),
        &[
            Asset {
                guid: MODEL,
                path: "Assets/Avatar/Avatar.fbx",
                bytes: avatar(&["Body"]),
                meta: model_meta(MODEL, &[("Body", SKIN)]),
            },
            skin(SKIN),
            Asset {
                guid: SKIN_TEXTURE,
                path: "Assets/Avatar/Textures/Skin.png",
                bytes: SKIN_PIXELS.to_vec(),
                meta: texture_meta(SKIN_TEXTURE),
            },
        ],
    );
    let dressed = || {
        let model =
            import(folder.path().join("Assets/Avatar/Avatar.fbx")).expect("the avatar is read");
        texture_bytes(&model, material(&model, "Body").textures.base_color) == Some(SKIN_PIXELS)
    };

    assert!(dressed());
    project(folder.path(), &[skin("0123456789abcdef0123456789abcdef0")]);
    assert!(
        !dressed(),
        "the material no longer carries the remapped guid"
    );
    project(folder.path(), &[skin(SKIN)]);
    assert!(dressed());
}
