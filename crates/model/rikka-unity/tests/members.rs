use std::path::Path;

use rikka_model::{Error, Import, Member, ModelFile, registry};
use rikka_types::CancelToken;

use crate::support::{
    Asset, LILTOON, avatar, lil_toon, material, model_meta, package, plain_meta, texture_bytes,
};

const AVATAR: &str = "073d8599573ed9a48a3982060c287675";
const QUEST: &str = "44d29e90cb1708f47a51a2b9c0cfa696";
const BODY: &str = "93cd55beced9b4641b4bc9f5d035817c";
const BODY_TEXTURE: &str = "70bc2168e695d9b4d9238bba09a32bd5";
const BODY_PIXELS: &[u8] = b"\x89PNG\r\n\x1a\nbody";
const AVATAR_MEMBER: &str = "Assets/Avatar/FBX/Avatar.fbx";
const QUEST_MEMBER: &str = "Assets/Avatar/FBX/Avatar_Quest.fbx";

fn packed(file: &Path, with_quest: bool) {
    let mut assets = vec![
        Asset {
            guid: BODY_TEXTURE,
            path: "Assets/Avatar/Textures/Body.png",
            bytes: BODY_PIXELS.to_vec(),
            meta: plain_meta(BODY_TEXTURE),
        },
        Asset {
            guid: BODY,
            path: "Assets/Avatar/Materials/Skin.mat",
            bytes: lil_toon("Skin", LILTOON, BODY_TEXTURE, 2000),
            meta: plain_meta(BODY),
        },
        Asset {
            guid: AVATAR,
            path: AVATAR_MEMBER,
            bytes: avatar(&["Body"]),
            meta: model_meta(AVATAR, &[("Body", BODY)]),
        },
    ];
    if with_quest {
        assets.push(Asset {
            guid: QUEST,
            path: QUEST_MEMBER,
            bytes: avatar(&["Body", "Hair"]),
            meta: model_meta(QUEST, &[]),
        });
    }
    package(file, &assets);
}

#[test]
fn package_members_import_dressed() {
    let folder = tempfile::tempdir().expect("scratch folder");
    let file = folder.path().join("Avatar.unitypackage");
    packed(&file, true);
    let shipped = registry();

    let members = shipped
        .container_for(&file)
        .expect("unity packages are containers")
        .members(&file, &CancelToken::new())
        .expect("the package lists its models");
    assert_eq!(
        members.entries(),
        [AVATAR_MEMBER, QUEST_MEMBER].map(Member::new)
    );

    let model = Import::file(
        &ModelFile::new(&file).with_member(AVATAR_MEMBER),
        shipped.clone(),
    )
    .run()
    .expect("the member is read");
    assert_eq!(
        texture_bytes(&model, material(&model, "Body").textures.base_color),
        Some(BODY_PIXELS)
    );

    let opened = Import::open(&file, shipped).run();
    assert!(matches!(opened, Err(Error::AmbiguousMember { members: 2 })));
}

#[test]
fn sole_member_opens_with_package() {
    let folder = tempfile::tempdir().expect("scratch folder");
    let file = folder.path().join("Avatar.unitypackage");
    packed(&file, false);

    let model = rikka_model::import(&file).expect("the sole model is read");

    assert_eq!(
        texture_bytes(&model, material(&model, "Body").textures.base_color),
        Some(BODY_PIXELS)
    );
}
