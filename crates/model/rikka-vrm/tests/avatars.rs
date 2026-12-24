use rikka_model_core::HumanBone;
use rikka_model_core::{OutlineWidth, Shading};
use rikka_vrm::{ExpressionPreset, LookAtKind, VrmVersion};

use crate::support::{avatar, vrm};

#[test]
fn sample_avatar_reads() {
    let model = avatar();
    assert_eq!(model.metadata.importer, "VRM");

    let vrm = vrm(&model);
    assert_eq!(vrm.version, VrmVersion::V1);
    assert_eq!(vrm.meta.name, "VRM1_Constraint_Twist_Sample");
    assert_eq!(vrm.meta.authors, vec!["pixiv Inc.".to_owned()]);
    assert!(vrm.meta.allow_redistribution);
    assert!(vrm.meta.thumbnail.is_some());

    assert_eq!(vrm.humanoid.missing().count(), 0);
    let head = vrm.bone(HumanBone::Head).expect("a head");
    assert!(model.node(head).name.contains("Head"));

    assert!(vrm.expression(&ExpressionPreset::Happy.into()).is_some());
    assert!(!vrm.spring_bone.springs.is_empty());
    assert!(!vrm.constraints.is_empty());
    assert_eq!(vrm.look_at.kind, LookAtKind::Bone);

    assert!(
        model
            .materials
            .iter()
            .all(|material| matches!(material.shading, Shading::Toon(_)))
    );
    let skin = model
        .materials
        .iter()
        .find(|material| material.name == "Body_00_SKIN")
        .expect("the skin");
    let Shading::Toon(toon) = skin.shading else {
        unreachable!()
    };
    assert!(skin.textures.shade.is_some());
    assert!(matches!(toon.outline.width, OutlineWidth::World(width) if width > 0.0));
}

#[test]
fn morphs_of_other_programs_show_presets() {
    let cases = [
        ("まばたき", Some(ExpressionPreset::Blink)),
        ("ｳｨﾝｸ２右", Some(ExpressionPreset::BlinkRight)),
        ("ウィンク", Some(ExpressionPreset::BlinkLeft)),
        ("fcl_all_joy", Some(ExpressionPreset::Happy)),
        ("vrc.v_e", Some(ExpressionPreset::Ee)),
        ("eyeBlinkLeft", Some(ExpressionPreset::BlinkLeft)),
        ("lookUp", Some(ExpressionPreset::LookUp)),
        ("基型", None),
    ];
    for (name, preset) in cases {
        assert_eq!(ExpressionPreset::recognize(name), preset, "{name}");
    }
}
