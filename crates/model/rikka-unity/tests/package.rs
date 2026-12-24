use rikka_model::{Alpha, Filter, OutlineWidth, Shading, Wrap, import};

use crate::support::{
    Asset, LILTOON, LILTOON_OUTLINE, LILTOON_TRANSPARENT, avatar, lil_toon, material, model_meta,
    package, place, plain_meta, texture_bytes, texture_meta,
};

const MODEL: &str = "073d8599573ed9a48a3982060c287675";
const BODY: &str = "93cd55beced9b4641b4bc9f5d035817c";
const HAIR: &str = "dabcfea0b0227044fa7a52e62e880498";
const BODY_TEXTURE: &str = "70bc2168e695d9b4d9238bba09a32bd5";
const HAIR_TEXTURE: &str = "0bc679bca5455f446937c5a26d531b62";
const BODY_PIXELS: &[u8] = b"\x89PNG\r\n\x1a\nbody";
const HAIR_PIXELS: &[u8] = b"\x89PNG\r\n\x1a\nhair";

fn shared_assets() -> Vec<Asset> {
    vec![
        Asset {
            guid: BODY_TEXTURE,
            path: "Assets/Avatar/Textures/Body_Base.png",
            bytes: BODY_PIXELS.to_vec(),
            meta: texture_meta(BODY_TEXTURE),
        },
        Asset {
            guid: HAIR_TEXTURE,
            path: "Assets/Avatar/Textures/Hair_Base.png",
            bytes: HAIR_PIXELS.to_vec(),
            meta: plain_meta(HAIR_TEXTURE),
        },
        Asset {
            guid: BODY,
            path: "Assets/Avatar/Materials/Skin.mat",
            bytes: lil_toon("Skin", LILTOON_OUTLINE, BODY_TEXTURE, 2000),
            meta: plain_meta(BODY),
        },
        Asset {
            guid: HAIR,
            path: "Assets/Avatar/Materials/Hair.mat",
            bytes: lil_toon("Hair", LILTOON_TRANSPARENT, HAIR_TEXTURE, 3000),
            meta: plain_meta(HAIR),
        },
    ]
}

#[test]
fn packaged_materials_dress_identical_model() {
    let folder = tempfile::tempdir().expect("scratch folder");
    let bytes = avatar(&["Body", "Hair"]);
    let model_path = folder.path().join("Avatar/FBX/Avatar.fbx");
    place(&model_path, &bytes);
    let mut assets = shared_assets();
    assets.push(Asset {
        guid: MODEL,
        path: "Assets/Avatar/FBX/Avatar.fbx",
        bytes,
        meta: model_meta(MODEL, &[("Body", BODY)]),
    });
    let package_path = folder.path().join("Avatar/Avatar.unitypackage");
    package(&package_path, &assets);

    let model = import(&model_path).expect("the avatar is read");

    assert_eq!(model.metadata.companions, [package_path]);
    let body = material(&model, "Body");
    assert_eq!(
        texture_bytes(&model, body.textures.base_color),
        Some(BODY_PIXELS)
    );
    assert_eq!(body.textures.shade, body.textures.base_color);
    assert_eq!(body.alpha, Alpha::Opaque);
    let Shading::Toon(toon) = body.shading else {
        panic!("lilToon reads as toon shading");
    };
    let OutlineWidth::World(width) = toon.outline.width else {
        panic!("lilToon outlines are world-sized");
    };
    assert!((width - 0.0008).abs() < 1e-7, "outline width {width}");
    let texture = model.texture(body.textures.base_color.expect("base texture"));
    assert_eq!(model.image(texture.image).name, "Body_Base.png");
    assert_eq!(
        (texture.sampler.filter, texture.sampler.wrap_u),
        (Filter::Nearest, Wrap::Clamp)
    );

    let hair = material(&model, "Hair");
    assert_eq!(
        texture_bytes(&model, hair.textures.base_color),
        Some(HAIR_PIXELS)
    );
    assert_eq!(hair.alpha, Alpha::Blend);
}

#[test]
fn renamed_model_follows_remapped_names() {
    let folder = tempfile::tempdir().expect("scratch folder");
    let model_path = folder.path().join("Avatar/FBX/Avatar_v1.0.4.fbx");
    place(&model_path, &avatar(&["Body", "Hair.001"]));
    let mut assets = shared_assets();
    assets.push(Asset {
        guid: MODEL,
        path: "Assets/Avatar/FBX/Avatar_v1.0.fbx",
        bytes: avatar(&["Body"]),
        meta: model_meta(MODEL, &[("Body", BODY), ("Hair", HAIR)]),
    });
    package(&folder.path().join("Avatar/Avatar.unitypackage"), &assets);

    let model = import(&model_path).expect("the avatar is read");

    assert_eq!(
        texture_bytes(&model, material(&model, "Body").textures.base_color),
        Some(BODY_PIXELS)
    );
    assert_eq!(
        texture_bytes(&model, material(&model, "Hair.001").textures.base_color),
        Some(HAIR_PIXELS)
    );
}

#[test]
fn unrelated_package_leaves_materials_alone() {
    let folder = tempfile::tempdir().expect("scratch folder");
    let model_path = folder.path().join("Downloads/Avatar.fbx");
    place(&model_path, &avatar(&["Hair", "Face"]));
    package(
        &folder.path().join("Downloads/Other.unitypackage"),
        &[
            Asset {
                guid: HAIR_TEXTURE,
                path: "Assets/Other/Hair_Base.png",
                bytes: HAIR_PIXELS.to_vec(),
                meta: plain_meta(HAIR_TEXTURE),
            },
            Asset {
                guid: HAIR,
                path: "Assets/Other/Hair.mat",
                bytes: lil_toon("Hair", LILTOON, HAIR_TEXTURE, 2000),
                meta: plain_meta(HAIR),
            },
        ],
    );

    let model = import(&model_path).expect("the avatar is read");

    assert!(model.textures.is_empty());
    assert!(matches!(material(&model, "Hair").shading, Shading::Pbr(_)));
}
