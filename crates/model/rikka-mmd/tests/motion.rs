use std::sync::Arc;

use rikka_mmd::{FRAMES_PER_SECOND, Puppet, Vmd, standard_skeleton};
use rikka_model_core::{Instance, Track};

use crate::support::{miku, motion, place, written};

const REACHED: f32 = 0.01;

#[test]
fn bone_tracks_match_motion() {
    let model = motion();
    let motion = model.extensions.get::<Vmd>().expect("the motion");
    let tracks = motion.bone_tracks();
    let last = motion.last_frame();
    for bone_frame in motion.bones.iter().step_by(37) {
        for frame in [
            0,
            bone_frame.frame / 2,
            bone_frame.frame,
            bone_frame.frame + 1,
            last + 10,
        ] {
            assert_eq!(
                tracks.at(&bone_frame.bone, frame as f32 + 0.25),
                motion.bone_at(&bone_frame.bone, frame as f32 + 0.25),
                "{} at {frame}",
                bone_frame.bone
            );
            assert_eq!(
                tracks.key(&bone_frame.bone, frame),
                motion
                    .bones
                    .iter()
                    .find(|key| key.bone == bone_frame.bone && key.frame == frame),
                "{} on {frame}",
                bone_frame.bone
            );
        }
    }
    assert!(tracks.at("no such bone", 1.0).is_none());
}

#[test]
fn motion_round_trips() {
    let model = motion();
    let again = written(&model, "motion.vmd");
    let one = model.extensions.get::<Vmd>().expect("the motion");
    let two = again.extensions.get::<Vmd>().expect("the motion again");
    assert_eq!(two.model, one.model);
    assert_eq!(two.bones.len(), one.bones.len());
    assert_eq!(two.morphs.len(), one.morphs.len());
    assert_eq!(two.properties.len(), one.properties.len());
    for (before, after) in one.bones.iter().zip(&two.bones) {
        assert_eq!(after.bone, before.bone);
        assert_eq!(after.frame, before.frame);
        assert_eq!(after.interpolation, before.interpolation);
        assert!(after.translation.abs_diff_eq(before.translation, 1e-4));
        assert!(
            after.rotation.dot(before.rotation).abs() > 1.0 - 1e-4,
            "{} on frame {} turns to {} rather than {}",
            before.bone,
            before.frame,
            after.rotation,
            before.rotation
        );
    }
}

#[test]
fn baked_motion_is_exact_at_keys_and_follows_curves_between() {
    let model = miku();
    let motion = motion();
    let vmd = motion.extensions.get::<Vmd>().expect("the motion");
    let tracks = vmd.bone_tracks();
    let animation = vmd.animation(&model);
    let mut keys_checked = 0;
    for channel in &animation.channels {
        let node = model.node(channel.target);
        let track = tracks.track(&node.name);
        let (Some(first), Some(last)) = (track.first(), track.last()) else {
            continue;
        };
        let rest = node.transform.translation;
        for frame in first.frame..=last.frame {
            let time = frame as f32 / FRAMES_PER_SECOND;
            let keyed = tracks.key(&node.name, frame).is_some();
            let (translation, rotation) =
                tracks.at(&node.name, frame as f32).expect("a keyed bone");
            match &channel.track {
                Track::Translation(curve) => {
                    let baked = curve.sample(time).expect("a baked translation");
                    let expected = rest + translation;
                    match keyed {
                        true => assert_eq!(baked, expected, "{} on {frame}", node.name),
                        false => assert!(
                            baked.abs_diff_eq(expected, 1e-3 * (1.0 + expected.length())),
                            "{} at {frame}: {baked} rather than {expected}",
                            node.name
                        ),
                    }
                }
                Track::Rotation(curve) => {
                    let baked = curve.sample(time).expect("a baked rotation");
                    match keyed {
                        true => assert!(
                            baked.dot(rotation).abs() > 1.0 - 1e-6,
                            "{} on {frame}: {baked} rather than {rotation}",
                            node.name
                        ),
                        false => assert!(
                            2.0 * (baked.inverse() * rotation).xyz().length() < 1e-3,
                            "{} at {frame}: {baked} rather than {rotation}",
                            node.name
                        ),
                    }
                }
                _ => continue,
            }
            keys_checked += usize::from(keyed);
        }
    }
    assert!(keys_checked > 100, "{keys_checked}");
}

#[test]
fn standard_skeleton_plays_motion_with_reaching_legs() {
    let motion = motion();
    let vmd = motion.extensions.get::<Vmd>().expect("a VMD motion");
    let model = Arc::new(standard_skeleton());
    let animation = vmd.animation(&model);
    let switches = vmd.switches(&model);
    let mut instance = Instance::new(Arc::clone(&model));
    for frame in (0..=vmd.last_frame()).step_by(5) {
        let time = frame as f32 / FRAMES_PER_SECOND;
        instance.pose_mut().reset(&model);
        animation.apply(time, instance.pose_mut());
        if let Some(puppet) = instance.rig_as_mut::<Puppet>() {
            switches.apply(time, puppet);
        }
        instance.refresh();
        assert!(
            instance.worlds().iter().all(|world| world.is_finite()),
            "frame {frame}"
        );
        for side in ["左", "右"] {
            let ankle = place(&model, &instance, &format!("{side}足首"));
            let goal = place(&model, &instance, &format!("{side}足ＩＫ"));
            let hip = place(&model, &instance, &format!("{side}足"));
            let reach = place(&model, &instance, &format!("{side}ひざ")).distance(hip)
                + ankle.distance(place(&model, &instance, &format!("{side}ひざ")));
            if goal.distance(hip) < reach * 0.98 {
                assert!(
                    ankle.distance(goal) < REACHED,
                    "{side} leg misses its goal by {} at frame {frame}",
                    ankle.distance(goal)
                );
            }
        }
    }
}
