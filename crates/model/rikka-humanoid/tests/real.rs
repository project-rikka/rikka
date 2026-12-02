use std::sync::Arc;

use rikka_fbx::FbxImporter;
use rikka_humanoid::Anatomy;
use rikka_model_core::{HumanBone, Import, Registry};
use rikka_vrm::{Vrm, VrmImporter};

const KNIGHT: &[u8] = include_bytes!("../../rikka-fbx/assets/knight.fbx");
const AVATAR: &[u8] = include_bytes!("../../rikka-vrm/assets/avatar.vrm");

use HumanBone as B;

#[test]
fn knight_maps_wrist_before_hand() {
    let model = Import::named_bytes(
        "knight.fbx",
        KNIGHT.to_vec(),
        Arc::new(Registry::new().with_importer(FbxImporter)),
    )
    .run()
    .expect("the knight reads");
    let anatomy = Anatomy::recognize(&model);
    let named = |bone: HumanBone| anatomy.node(bone).map(|node| model.node(node).name.clone());
    assert_eq!(anatomy.humanoid().missing().count(), 0);
    for (bone, name) in [
        (B::Hips, "hips"),
        (B::Spine, "spine"),
        (B::Head, "head"),
        (B::LeftUpperArm, "upperarm.l"),
        (B::LeftLowerArm, "lowerarm.l"),
        (B::LeftHand, "wrist.l"),
        (B::RightHand, "wrist.r"),
        (B::LeftUpperLeg, "upperleg.l"),
        (B::RightFoot, "foot.r"),
        (B::LeftToes, "toes.l"),
    ] {
        assert_eq!(named(bone).as_deref(), Some(name), "{bone}");
    }
}

#[test]
fn avatar_keeps_declared_humanoid() {
    let model = Import::named_bytes(
        "avatar.vrm",
        AVATAR.to_vec(),
        Arc::new(Registry::new().with_importer(VrmImporter)),
    )
    .run()
    .expect("the avatar reads");
    let anatomy = Anatomy::recognize(&model);
    let vrm = model.extensions.get::<Vrm>().expect("an avatar");
    assert_eq!(anatomy.humanoid(), &vrm.humanoid);
    assert!(anatomy.forward().z > 0.9, "{:?}", anatomy.forward());
    assert!(
        anatomy
            .swings()
            .iter()
            .any(|swing| swing.bone() == Some(HumanBone::Head))
    );
}
