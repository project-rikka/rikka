use animator_body::{HumanBone, Mapping};
use rikka_humanoid::Anatomy;
use rikka_model_core::Model;

use crate::support::miku;

fn named(model: &Model, bone: HumanBone, mapping: &Mapping) -> String {
    model
        .node(mapping.node(bone).expect("a mapped bone"))
        .name
        .clone()
}

#[test]
fn maps_required_bones_and_fingers() {
    let model = miku();
    let mapping =
        Mapping::from_anatomy(&model, &Anatomy::recognize(&model)).expect("miku is human");
    for bone in [
        HumanBone::Hips,
        HumanBone::Spine,
        HumanBone::Chest,
        HumanBone::Neck,
        HumanBone::Head,
        HumanBone::LeftEye,
        HumanBone::RightEye,
        HumanBone::LeftShoulder,
        HumanBone::RightShoulder,
        HumanBone::LeftToes,
        HumanBone::RightToes,
    ] {
        assert!(mapping.node(bone).is_some(), "{bone} is mapped");
    }
    for bone in HumanBone::ALL
        .iter()
        .skip_while(|bone| **bone != HumanBone::LeftUpperLeg)
    {
        assert!(mapping.node(*bone).is_some(), "{bone} is mapped");
    }
    assert!(mapping.node(HumanBone::Jaw).is_none());
    assert!(mapping.node(HumanBone::UpperChest).is_none());

    assert_eq!(named(&model, HumanBone::Hips, &mapping), "腰");
    assert_eq!(model.node(mapping.carrier()).name, "全ての親");
    assert_eq!(
        named(&model, HumanBone::LeftThumbMetacarpal, &mapping),
        "左親指０"
    );
    assert_eq!(
        named(&model, HumanBone::RightIndexDistal, &mapping),
        "右人指３"
    );
    assert_eq!(named(&model, HumanBone::LeftToes, &mapping), "左足先EX");
    let twist = |bone| {
        model
            .node(mapping.twist(bone).expect("a twist bone"))
            .name
            .clone()
    };
    assert_eq!(twist(HumanBone::LeftUpperArm), "左腕捩");
    assert_eq!(twist(HumanBone::RightLowerArm), "右手捩");
}
