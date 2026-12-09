use rikka_humanoid::Anatomy;
use rikka_model_core::HumanBone;
use rikka_physics_tailor::{Limb, PieceKind, Preset};

use crate::support::{miku, miku_asset};

const LIMBS: [(HumanBone, Limb); 16] = [
    (HumanBone::LeftShoulder, Limb::LeftArm),
    (HumanBone::LeftUpperArm, Limb::LeftArm),
    (HumanBone::LeftLowerArm, Limb::LeftArm),
    (HumanBone::LeftHand, Limb::LeftArm),
    (HumanBone::RightShoulder, Limb::RightArm),
    (HumanBone::RightUpperArm, Limb::RightArm),
    (HumanBone::RightLowerArm, Limb::RightArm),
    (HumanBone::RightHand, Limb::RightArm),
    (HumanBone::LeftUpperLeg, Limb::LeftLeg),
    (HumanBone::LeftLowerLeg, Limb::LeftLeg),
    (HumanBone::LeftFoot, Limb::LeftLeg),
    (HumanBone::RightUpperLeg, Limb::RightLeg),
    (HumanBone::RightLowerLeg, Limb::RightLeg),
    (HumanBone::RightFoot, Limb::RightLeg),
    (HumanBone::Head, Limb::Head),
    (HumanBone::Hips, Limb::Torso),
];

#[test]
fn humanoid_nodes_map_to_their_limbs() {
    let anatomy = Anatomy::recognize(miku());
    let asset = miku_asset();
    assert_eq!(asset.limbs.len(), miku().nodes.len());
    for (bone, limb) in LIMBS {
        let node = anatomy
            .node(bone)
            .unwrap_or_else(|| panic!("the sample has no {bone:?}"));
        assert_eq!(asset.limbs[node.index()], Some(limb), "{bone:?}");
    }
}

#[test]
fn arms_lie_outside_the_skirt_and_strands_list_no_limbs() {
    let asset = miku_asset();
    let skirt = asset
        .pieces
        .iter()
        .find(|piece| piece.preset == Preset::Skirt)
        .expect("the sample wears a skirt");
    for limb in [Limb::LeftArm, Limb::RightArm] {
        assert!(
            skirt.outside.contains(&limb),
            "{limb:?} is not outside the skirt: {:?}",
            skirt.outside
        );
    }
    for limb in [Limb::Torso, Limb::LeftLeg, Limb::RightLeg] {
        assert!(
            !skirt.outside.contains(&limb),
            "{limb:?} is listed outside the skirt: {:?}",
            skirt.outside
        );
    }
    for piece in asset
        .pieces
        .iter()
        .filter(|piece| piece.kind == PieceKind::Strands)
    {
        assert!(
            piece.outside.is_empty(),
            "{} lists {:?}",
            piece.name,
            piece.outside
        );
    }
}
