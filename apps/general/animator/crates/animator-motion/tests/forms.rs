use std::sync::Arc;

use animator_motion::{Automation, DetailPlayback, MotionBake, Take};
use rikka_mmd::{FRAMES_PER_SECOND, Puppet};
use rikka_model_core::Instance;
use rikka_model_core::glam::Vec3;

use crate::support::{BODY, MODEL, dance, miku};

const EYE: Vec3 = Vec3::new(0.0, 1.5, 3.0);
const BAKED_SHARE: f32 = 0.005;
const IMPORT_MARGIN: f32 = 1.05;
const FRAME_STRIDE: usize = 5;

fn bake_of(take: &Take) -> MotionBake {
    let human = take.human.as_ref().expect("a human motion");
    let bake = MotionBake::new(Arc::clone(&BODY), None, human, |_| EYE);
    bake.wait();
    bake
}

fn joints(take: &Take, bake: Option<&MotionBake>, frame: u32) -> Vec<Vec3> {
    let detail = DetailPlayback::new(&MODEL, Arc::new(take.clone()));
    let time = frame as f32 / FRAMES_PER_SECOND;
    let mut instance = Instance::new(Arc::clone(&MODEL));
    detail.pose(time, &mut instance);
    if let Some(bake) = bake {
        bake.write(time, instance.pose_mut());
        if let Some(puppet) = instance.rig_as_mut::<Puppet>() {
            BODY.release(puppet);
        }
    }
    instance.refresh();
    BODY.driven_nodes()
        .iter()
        .map(|node| instance.world(*node).w_axis.truncate())
        .collect()
}

fn height() -> f32 {
    let rest = joints(&Take::default(), None, 0);
    let (low, high) = rest.iter().fold((f32::MAX, f32::MIN), |(low, high), at| {
        (low.min(at.y), high.max(at.y))
    });
    high - low
}

fn misses(one: &[Vec3], two: &[Vec3]) -> impl Iterator<Item = f32> {
    one.iter().zip(two).map(|(one, two)| one.distance(*two))
}

#[test]
fn vmd_keeps_every_bone_key_in_detail_editing() {
    let motion = dance();
    let exact = Take::from_vmd_bones(miku(true), &motion).expect("miku plays VMD natively");
    let mut keyed: Vec<(&str, u32)> = motion
        .bones
        .iter()
        .map(|frame| (frame.bone.as_str(), frame.frame))
        .collect();
    keyed.sort_unstable();
    keyed.dedup();
    assert!(exact.human.is_none());
    assert_eq!(exact.bones.all_keys().count(), keyed.len());
    assert!(exact.keys_body_bones(miku(true)));
}

#[test]
fn muscles_bake_into_bone_keys_that_play_the_same_pose() {
    let muscled = Take::from_vmd(miku(true), dance());
    let bake = bake_of(&muscled);
    let boned = muscled.to_bones(&MODEL, &BODY, &bake);
    assert!(boned.human.is_none());
    assert!(boned.keys_body_bones(miku(true)));
    assert_eq!(boned.last_frame(), muscled.last_frame());
    let height = height();
    for frame in (0..bake.frames()).step_by(FRAME_STRIDE) {
        let want = joints(&muscled, Some(&bake), frame);
        let got = joints(&boned, None, frame);
        let most = misses(&want, &got).fold(0.0, f32::max);
        assert!(
            most <= BAKED_SHARE * height,
            "frame {frame}: a joint misses by {most} of {height}"
        );
    }
}

fn mean_miss(boned: &Take, muscled: &Take) -> f32 {
    let bake = bake_of(muscled);
    let frames: Vec<u32> = (0..=boned.last_frame()).step_by(FRAME_STRIDE).collect();
    let total: f32 = frames
        .iter()
        .map(|frame| {
            let want = joints(boned, None, *frame);
            let got = joints(muscled, Some(&bake), *frame);
            misses(&want, &got).sum::<f32>() / want.len() as f32
        })
        .sum();
    total / frames.len() as f32
}

#[test]
fn bone_keys_become_muscles_as_faithfully_as_an_easy_import() {
    let motion = dance();
    let boned = Take::from_vmd_bones(miku(true), &motion).expect("miku plays VMD natively");
    let muscled = boned.to_muscles(miku(true));
    let human = muscled.human.as_ref().expect("the dance moves the body");
    assert!(!human.is_empty());
    assert_eq!(human.settings, Automation::default());
    assert!(!muscled.keys_body_bones(miku(true)));
    let imported = Take::from_vmd(miku(true), motion);
    let converted = mean_miss(&boned, &muscled);
    let baseline = mean_miss(&boned, &imported);
    assert!(
        converted <= baseline * IMPORT_MARGIN,
        "converted joints miss by {converted} on average, an easy import by {baseline}"
    );
}
