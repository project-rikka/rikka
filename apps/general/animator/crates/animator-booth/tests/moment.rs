use std::sync::Arc;

use animator_body::{Body, Faces, HumanPose};
use animator_booth::expressive_frame;
use animator_motion::{Recipient, Retarget};
use rikka_model::ImportOptions;
use rikka_model::glam::Vec3;
use rikka_model::humanoid::Anatomy;
use rikka_model::mmd::Vmd;

const MOTION: &str = "../../../../../crates/model/rikka-mmd/assets/mmd/motion.vmd";
const EYE: Vec3 = Vec3::new(0.0, 0.8, 3.6);

fn bent(pose: &HumanPose, rest: &HumanPose) -> f32 {
    pose.muscles
        .iter()
        .zip(&rest.muscles)
        .map(|(muscle, resting)| (muscle - resting).abs())
        .sum()
}

#[test]
fn expressive_frame_skips_opening_and_bends_body() {
    let model = animator_mannequin::model();
    let anatomy = Anatomy::recognize(&model);
    let body = Arc::new(Body::from_anatomy(&model, &anatomy).expect("a body"));
    let bytes = std::fs::read(MOTION).expect("the sample motion");
    let vmd = Vmd::read(&bytes, &ImportOptions::default()).expect("a vmd");
    let mut retarget = Retarget::from_vmd(
        Recipient {
            faces: Arc::new(Faces::from_model(&model)),
            body: Some(Arc::clone(&body)),
            model,
        },
        &vmd,
    );
    let rest = *body.rest_pose();
    let last = retarget.frames() - 1;
    let mut pose_at = |frame: u32| retarget.pose_at(frame as f32, EYE);
    let frame = expressive_frame(last, &rest, &mut pose_at);
    assert!(last > 60, "sample motion lasts {last} frames");
    assert!((30..=last).contains(&frame), "frame {frame} of {last}");
    let chosen = bent(&pose_at(frame).expect("a pose"), &rest);
    let opening = bent(&pose_at(30).expect("a pose"), &rest);
    assert!(chosen >= opening, "chosen {chosen} opening {opening}");
}
