use std::sync::Arc;

use animator_body::{Body, Dof, HumanBone, HumanPose, muscle_of, muscles};
use rikka_humanoid::Anatomy;
use rikka_mmd::{Puppet, Vmd};
use rikka_model_core::glam::Quat;
use rikka_model_core::{Instance, Model, NodeId};

use crate::support::{avatar, miku, read};

const DANCE: &[u8] =
    include_bytes!("../../../../../../crates/model/rikka-mmd/assets/mmd/motion.vmd");
const FRAMES_PER_SECOND: f32 = 30.0;
const MOST_DEGREES: f32 = 1.0;

fn node(model: &Model, name: &str) -> NodeId {
    let index = model
        .nodes
        .iter()
        .position(|node| node.name == name)
        .unwrap_or_else(|| panic!("{name} exists"));
    NodeId(index as u32)
}

fn turn(instance: &Instance, node: NodeId) -> Quat {
    instance.world(node).to_scale_rotation_translation().1
}

fn written(body: &Body, model: &Arc<Model>, pose: &HumanPose) -> Instance {
    let mut instance = Instance::new(Arc::clone(model));
    instance.pose_mut().reset(model);
    body.write(pose, instance.pose_mut());
    if let Some(puppet) = instance.rig_as_mut::<Puppet>() {
        body.release(puppet);
    }
    instance.refresh();
    instance
}

#[test]
fn adopted_pose_turns_the_trunk_from_its_own_rest() {
    let human =
        |model: &Model| Body::from_anatomy(model, &Anatomy::recognize(model)).expect("a human");
    let (source, target) = (human(&miku()), human(&avatar()));
    let apart = |one: Quat, other: Quat| one.angle_between(other).to_degrees();

    let adopted = target.adopt(source.rest_pose(), &source);

    let (now, rest) = (target.fk(&adopted), target.fk(target.rest_pose()));
    let posed = source.fk(source.rest_pose());
    for bone in [
        HumanBone::Spine,
        HumanBone::Chest,
        HumanBone::Neck,
        HumanBone::Head,
        HumanBone::LeftShoulder,
        HumanBone::RightShoulder,
    ] {
        let turned = apart(now.rotation(bone), rest.rotation(bone));
        assert!(turned < MOST_DEGREES, "{bone} leaves its rest by {turned}°");
    }
    for bone in [
        HumanBone::Hips,
        HumanBone::LeftUpperArm,
        HumanBone::RightLowerArm,
        HumanBone::LeftUpperLeg,
    ] {
        let turned = apart(now.rotation(bone), posed.rotation(bone));
        assert!(
            turned < MOST_DEGREES,
            "{bone} strays from the source by {turned}°"
        );
    }
    assert_eq!(source.adopt(&adopted, &source), adopted);
}

#[test]
fn mmd_motion_survives_reading_and_writing() {
    let model = Arc::new(miku());
    let body = Body::from_anatomy(&model, &Anatomy::recognize(&model)).expect("miku is human");
    let vmd = read(DANCE, "motion.vmd")
        .extensions
        .remove::<Vmd>()
        .expect("a VMD motion");
    let animation = vmd.animation(&model);
    let switches = vmd.switches(&model);
    let compared = [
        "下半身",
        "上半身",
        "上半身2",
        "頭",
        "左腕捩",
        "右腕捩",
        "左手首",
        "右手首",
        "左足",
        "右足",
    ]
    .map(|name| (name, node(&model, name)));
    let mut played = Instance::new(Arc::clone(&model));
    for frame in (0..=vmd.last_frame()).step_by(5) {
        let seconds = frame as f32 / FRAMES_PER_SECOND;
        played.pose_mut().reset(&model);
        animation.apply(seconds, played.pose_mut());
        if let Some(puppet) = played.rig_as_mut::<Puppet>() {
            switches.apply(seconds, puppet);
        }
        played.refresh();
        let again = written(&body, &model, &body.read(&played));
        for (name, node) in compared {
            let apart = turn(&played, node)
                .angle_between(turn(&again, node))
                .to_degrees();
            assert!(
                apart < MOST_DEGREES,
                "{name} turns {apart}° apart at frame {frame}"
            );
        }
    }
}

#[test]
fn vrm_limbs_share_twist_with_the_joint_below() {
    let model = Arc::new(avatar());
    let body =
        Body::from_anatomy(&model, &Anatomy::recognize(&model)).expect("the avatar is human");
    let node = |bone| body.mapping().node(bone).expect("a mapped bone");
    let twist = 80f32.to_radians();
    for (bone, below) in [
        (HumanBone::LeftLowerArm, HumanBone::LeftHand),
        (HumanBone::RightUpperArm, HumanBone::RightLowerArm),
        (HumanBone::LeftUpperLeg, HumanBone::LeftLowerLeg),
        (HumanBone::RightLowerLeg, HumanBone::RightFoot),
    ] {
        let index = muscle_of(bone, Dof::Twist).expect("a twisting bone");
        let mut twisted = *body.rest_pose();
        twisted.muscles[index] = muscles()[index].value(twist);
        let still = written(&body, &model, body.rest_pose());
        let turned = written(&body, &model, &twisted);
        let rolled = |bone| {
            turn(&still, node(bone))
                .angle_between(turn(&turned, node(bone)))
                .to_degrees()
        };
        let whole = twist.to_degrees();
        assert!(
            (rolled(bone) - whole / 2.0).abs() < MOST_DEGREES,
            "{bone} keeps half"
        );
        assert!(
            (rolled(below) - whole).abs() < MOST_DEGREES,
            "{below} turns whole"
        );
    }
}
