use rikka_model_core::{HumanBone, Side};

#[test]
fn bones_mirror_onto_their_opposite_and_reach_the_hips() {
    for &bone in HumanBone::ALL {
        let mirrored = bone.mirrored();
        assert_eq!(mirrored.side(), bone.side().opposite(), "{bone}");
        assert_eq!(mirrored.mirrored(), bone, "{bone}");
        assert_eq!(bone.side() == Side::Center, mirrored == bone, "{bone}");
        assert_eq!(
            bone.parent().map(HumanBone::mirrored),
            mirrored.parent(),
            "{bone}"
        );

        let mut current = bone;
        let mut steps = 0;
        while let Some(parent) = current.parent() {
            current = parent;
            steps += 1;
            assert!(steps <= HumanBone::ALL.len(), "{bone} loops");
        }
        assert_eq!(current, HumanBone::Hips, "{bone}");
    }
}
