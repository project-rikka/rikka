use std::sync::{Arc, LazyLock};

use animator_body::{HumanBone, Limb};
use animator_fit::Physique;
use animator_motion::{HumanMotion, MotionBake, Part, Tag};
use animator_solve::reach;
use rikka_humanoid::Anatomy;
use rikka_model_core::glam::Vec3;
use rikka_physics_tailor::{ClothAnalysis, ClothSettings, Wearer};

use crate::evaluate::{baked, dancing, eye, keyed, rest};
use crate::support::{BODY, MODEL};

static PHYSIQUE: LazyLock<Arc<Physique>> = LazyLock::new(|| {
    let anatomy = Anatomy::recognize(&MODEL);
    let analysis =
        ClothAnalysis::new(&MODEL, &anatomy, &ClothSettings::new()).expect("miku analyses");
    let wearer = Wearer::from_model(&MODEL, &anatomy, &analysis).expect("miku has a skin");
    Arc::new(Physique::new(&BODY, &MODEL, &wearer))
});

fn reaching(torso: f32) -> HumanMotion {
    let mut motion = dancing(torso);
    let chest = BODY.fk(&rest()).position(HumanBone::UpperChest);
    for (step, frame) in (0..=400).step_by(40).enumerate() {
        let ahead = if step % 2 == 0 { 0.3 } else { 0.0 } * BODY.scale();
        let mut pose = rest();
        reach(
            &BODY,
            &mut pose,
            Limb::LeftArm,
            chest + Vec3::Z * ahead,
            None,
            1.0,
        );
        motion.insert(keyed(Part::LeftArm, frame, Tag::Smooth, &pose, |_| ()));
    }
    motion
}

fn plain(mut motion: HumanMotion) -> HumanMotion {
    motion.settings.fitting = false;
    motion.settings.jiggle = 0.0;
    motion
}

#[test]
fn fitting_removes_hand_from_chest() {
    let sunk = |fitting: bool, gap: f32| {
        let mut motion = plain(reaching(0.0));
        motion.settings.fitting = fitting;
        let motion_bake = baked(MotionBake::new(
            Arc::clone(&BODY),
            Some(Arc::clone(&PHYSIQUE)),
            &motion,
            eye,
        ));
        let worlds = BODY.fk(&motion_bake.pose_at(40));
        BODY.bulk().holds(
            &worlds,
            worlds.position(HumanBone::LeftHand),
            gap * BODY.scale(),
        )
    };
    assert!(
        sunk(false, -0.03),
        "unfitted, the hand sinks into the chest"
    );
    assert!(!sunk(true, 0.0), "fitted, the hand rests on it");
}
