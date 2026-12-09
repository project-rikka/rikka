use std::sync::{Arc, LazyLock};

use animator_body::{Body, Faces, HumanBone, HumanPose};
use animator_motion::{Clip, Evaluator, Part, Take, Target};
use rikka_humanoid::Anatomy;
use rikka_model::glam::Vec3;
use rikka_model::{Import, Model, registry};

use crate::support::{BODY, dance, miku};

const AVATAR: &[u8] = include_bytes!("../../../../../../crates/model/rikka-vrm/assets/avatar.vrm");
const KNIGHT: &[u8] = include_bytes!("../../../../../../crates/model/rikka-fbx/assets/knight.fbx");
const MEAN_DEGREES: f32 = 5.0;
const MOST_DEGREES: f32 = 20.0;

struct Figure {
    model: Arc<Model>,
    body: Body,
    faces: Faces,
}

impl Figure {
    fn read(name: &str, bytes: &[u8]) -> Self {
        let model = Arc::new(
            Import::named_bytes(name, bytes.to_vec(), registry())
                .run()
                .unwrap_or_else(|error| panic!("{name} reads: {error}")),
        );
        Self {
            body: Body::from_anatomy(&model, &Anatomy::recognize(&model))
                .unwrap_or_else(|error| panic!("{name} is human: {error}")),
            faces: Faces::from_model(&model),
            model,
        }
    }

    fn target(&self) -> Target<'_> {
        Target {
            model: &self.model,
            body: Some(&self.body),
            faces: &self.faces,
        }
    }
}

static AVATAR_FIGURE: LazyLock<Figure> = LazyLock::new(|| Figure::read("avatar.vrm", AVATAR));
static KNIGHT_FIGURE: LazyLock<Figure> = LazyLock::new(|| Figure::read("knight.fbx", KNIGHT));

fn evaluated(body: &Body, take: &Take, frames: impl Iterator<Item = u32>) -> Vec<HumanPose> {
    let mut quiet = take.human.clone().expect("a human motion");
    quiet.settings.secondary = 0.0;
    let mut evaluator = Evaluator::new(body, &quiet);
    frames
        .map(|frame| evaluator.evaluate(frame, Vec3::ZERO))
        .collect()
}

const COMPARED: [HumanBone; 9] = [
    HumanBone::Hips,
    HumanBone::Spine,
    HumanBone::Head,
    HumanBone::LeftUpperArm,
    HumanBone::RightUpperArm,
    HumanBone::LeftLowerArm,
    HumanBone::RightLowerArm,
    HumanBone::LeftUpperLeg,
    HumanBone::RightLowerLeg,
];

const RESTING: [HumanBone; 2] = [HumanBone::Spine, HumanBone::Head];

#[test]
fn vmd_on_vrm_follows_vmd_on_pmx() {
    let motion = dance();
    let avatar = &*AVATAR_FIGURE;
    let on_vrm = Take::from_vmd(avatar.target(), motion.clone());
    let on_pmx = Take::from_vmd(miku(true), motion.clone());
    let human = on_vrm.human.as_ref().expect("the dance moves the avatar");
    for part in Part::ALL {
        assert!(!human.parts().keys(&part).is_empty(), "{part:?}");
    }
    assert!(on_vrm.bones.is_empty() && on_vrm.switches.is_empty());
    let frames = || (0..=motion.last_frame()).step_by(7);
    let vrm_poses = evaluated(&avatar.body, &on_vrm, frames());
    let pmx_poses = evaluated(&BODY, &on_pmx, frames());
    let turn = |body: &Body, pose: &HumanPose, bone: HumanBone| {
        let turned = body.fk(pose).joint(bone).rotation;
        match RESTING.contains(&bone) {
            true => turned * body.fk(body.rest_pose()).joint(bone).rotation.inverse(),
            false => turned,
        }
    };
    for bone in COMPARED {
        let apart: Vec<f32> = vrm_poses
            .iter()
            .zip(&pmx_poses)
            .map(|(vrm, pmx)| {
                let one = turn(&avatar.body, vrm, bone);
                let two = turn(&BODY, pmx, bone);
                one.angle_between(two).to_degrees()
            })
            .collect();
        let mean = apart.iter().sum::<f32>() / apart.len() as f32;
        let most = apart.iter().copied().fold(0.0, f32::max);
        assert!(mean < MEAN_DEGREES, "{bone} turns {mean}° apart on average");
        assert!(most < MOST_DEGREES, "{bone} turns up to {most}° apart");
    }
}

#[test]
fn fbx_clip_drives_vrm_and_its_own_figure() {
    let knight = &*KNIGHT_FIGURE;
    let index = knight
        .model
        .animations
        .iter()
        .position(|animation| animation.name.contains("Unarmed_Melee_Attack_Punch_A"))
        .expect("the knight punches");
    let clip = Clip::new(Arc::clone(&knight.model), index).expect("a clip");
    assert!(clip.is_human());
    for target in [AVATAR_FIGURE.target(), knight.target(), miku(true)] {
        let take = Take::from_clip(target, &clip);
        let human = take.human.as_ref().expect("the punch moves the figure");
        assert!(
            !human.parts().keys(&Part::RightArm).is_empty()
                || !human.parts().keys(&Part::LeftArm).is_empty()
        );
        let body = target.body.expect("a body");
        for pose in evaluated(body, &take, 0..=take.last_frame()) {
            assert!(
                pose.root_pos.is_finite() && pose.muscles.iter().all(|muscle| muscle.is_finite())
            );
        }
    }
}
