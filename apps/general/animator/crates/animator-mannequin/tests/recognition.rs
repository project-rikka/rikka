use rikka_humanoid::Anatomy;
use rikka_model_core::HumanBone;

const FINGERS: [HumanBone; 6] = [
    HumanBone::LeftIndexProximal,
    HumanBone::LeftIndexDistal,
    HumanBone::LeftLittleDistal,
    HumanBone::RightThumbDistal,
    HumanBone::RightMiddleIntermediate,
    HumanBone::RightRingProximal,
];

#[test]
fn mannequin_maps_every_required_bone() {
    let model = animator_mannequin::model();
    let anatomy = Anatomy::recognize(&model);
    let humanoid = anatomy.humanoid();
    assert_eq!(humanoid.missing().collect::<Vec<_>>(), Vec::new());
    for bone in [
        HumanBone::Chest,
        HumanBone::UpperChest,
        HumanBone::Neck,
        HumanBone::LeftShoulder,
        HumanBone::RightToes,
    ]
    .into_iter()
    .chain(FINGERS)
    {
        assert!(humanoid.bone(bone).is_some(), "{bone:?} is unmapped");
    }
}
