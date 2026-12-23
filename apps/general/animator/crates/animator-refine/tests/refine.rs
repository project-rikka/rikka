use std::f32::consts::TAU;

use animator_body::{Dof, HumanBone, HumanPose, Limb, muscle_of, muscles};
use animator_refine::{Dial, Performance, Preset, Recipe, Request, refine};
use animator_solve::reach;
use rikka_model_core::glam::Vec3;

use crate::support::{BODY, DANCED, held, lowest_sole, places, refined, rest, sharpest_turn};

const FRAMES: usize = 180;
const BEAT: usize = 20;
const RAISED: f32 = 1.1;
const EASED_STEP: f32 = 0.012;

fn bent(pose: &mut HumanPose, bone: HumanBone, dof: Dof, by: f32) {
    let index = muscle_of(bone, dof).expect("the joint bends this way");
    let muscle = &muscles()[index];
    pose.muscles[index] = muscle.value(muscle.angle(pose.muscles[index]) + by);
}

fn waving() -> Vec<HumanPose> {
    (0..FRAMES)
        .map(|frame| {
            let along = (frame % BEAT) as f32 / BEAT as f32;
            let share = match (frame / BEAT).is_multiple_of(2) {
                true => along,
                false => 1.0 - along,
            };
            let mut pose = rest();
            bent(
                &mut pose,
                HumanBone::LeftUpperArm,
                Dof::Bend,
                RAISED * share,
            );
            bent(
                &mut pose,
                HumanBone::LeftLowerArm,
                Dof::Bend,
                RAISED * share,
            );
            pose
        })
        .collect()
}

fn sliding() -> Vec<HumanPose> {
    let ankles = [Limb::LeftLeg, Limb::RightLeg].map(|leg| BODY.fk(&rest()).joint(leg.chain()[2]));
    (0..FRAMES)
        .map(|frame| {
            let drift = 0.04 * (TAU * frame as f32 / 60.0).sin() * BODY.scale();
            let mut pose = rest();
            pose.root_pos.y -= 0.04;
            for (leg, ankle) in [Limb::LeftLeg, Limb::RightLeg].into_iter().zip(ankles) {
                let goal = ankle.position + Vec3::X * drift;
                reach(&BODY, &mut pose, leg, goal, Some(ankle.rotation), 1.0);
            }
            pose
        })
        .collect()
}

fn trembling() -> Vec<HumanPose> {
    let mut poses = DANCED.clone();
    for (frame, pose) in poses.iter_mut().enumerate() {
        let shake = 0.03 * if frame % 2 == 0 { 1.0 } else { -1.0 };
        bent(pose, HumanBone::RightUpperArm, Dof::Bend, shake);
        bent(pose, HumanBone::Head, Dof::Twist, shake);
    }
    poses
}

#[test]
fn neutral_recipe_changes_nothing() {
    let after = refined(&DANCED, &Recipe::neutral());
    assert_eq!(after.poses, *DANCED);
    assert_eq!(after.before, after.after);
}

#[test]
fn stopped_work_gives_nothing() {
    let performance = Performance {
        body: &BODY,
        physique: None,
        poses: &DANCED,
        pinned: &vec![[0.0; 2]; DANCED.len()],
    };
    let request = Request {
        recipe: &Recipe::default(),
        measured: false,
        proceed: &|share| share < 0.4,
    };
    assert!(refine(performance, request).is_none());
}

#[test]
fn planted_feet_stop_sliding() {
    let poses = sliding();
    let after = refined(&poses, &Recipe::neutral().with(Dial::Footing, 1.0));
    assert!(after.before.skating > 5.0, "{:?}", after.before);
    assert!(after.after.skating < 0.5, "{:?}", after.after);
    for (frame, pose) in after.poses.iter().enumerate() {
        let low = lowest_sole(pose);
        assert!(low > -0.004, "a sole sinks to {low} at frame {frame}");
    }
}

fn raised(height: impl Fn(usize) -> f32) -> Vec<HumanPose> {
    (0..FRAMES)
        .map(|frame| {
            let mut pose = rest();
            pose.root_pos.y += height(frame);
            pose
        })
        .collect()
}

#[test]
fn floating_bodies_land_and_leaps_stay() {
    let footed = Recipe::neutral().with(Dial::Footing, 1.0);
    let eased = |along: f32| {
        let along = along.clamp(0.0, 1.0);
        along * along * (3.0 - 2.0 * along)
    };
    let floating = raised(|frame| {
        let frame = frame as f32;
        0.06 * eased((frame - 70.0) / 10.0) * eased((130.0 - frame) / 10.0)
    });
    let after = refined(&floating, &footed);
    assert!(after.before.floating > 1.0, "{:?}", after.before);
    assert!(after.after.floating < 0.3, "{:?}", after.after);
    let hanging = after.poses.iter().map(lowest_sole).fold(0.0, f32::max);
    assert!(hanging < 0.02, "the feet still hang at {hanging}");

    let leap = 12.0;
    let leaping = raised(|frame| {
        let share = (frame as f32 - 80.0) / leap;
        0.2 * (4.0 * share * (1.0 - share)).max(0.0)
    });
    let after = refined(&leaping, &footed);
    let highest = lowest_sole(&after.poses[86]);
    assert!(highest > 0.17, "the leap shrinks to {highest}");
}

#[test]
fn joints_stay_within_range_and_speed() {
    let switched: Vec<HumanPose> = (0..FRAMES)
        .map(|frame| {
            let mut pose = rest();
            bent(&mut pose, HumanBone::Head, Dof::Twist, 1.3);
            if frame >= FRAMES / 2 {
                bent(&mut pose, HumanBone::LeftUpperArm, Dof::Bend, 1.2);
            }
            pose
        })
        .collect();
    let after = refined(&switched, &Recipe::neutral().with(Dial::Joints, 1.0));
    assert_eq!(after.before.strained, 1.0);
    assert_eq!(after.after.strained, 0.0);
    assert!(sharpest_turn(&switched) > 1.1);
    assert!(
        sharpest_turn(&after.poses) < 0.6,
        "the arm still switches by {}",
        sharpest_turn(&after.poses)
    );
    let hand = |poses: &[HumanPose]| places(poses, HumanBone::LeftHand)[FRAMES - 1];
    let missed = hand(&switched).distance(hand(&after.poses));
    assert!(missed < 0.02, "the pose is missed by {missed}");
}

#[test]
fn abrupt_starts_gather_speed() {
    let poses: Vec<HumanPose> = (0..FRAMES)
        .map(|frame| {
            let since = frame.saturating_sub(BEAT) as f32;
            let mut pose = rest();
            let raise = RAISED * (1.0 - (-since / 6.0).exp());
            bent(&mut pose, HumanBone::LeftUpperArm, Dof::Bend, raise);
            pose
        })
        .collect();
    let after = refined(&poses, &Recipe::neutral().with(Dial::Flow, 1.0));
    let steps = |poses: &[HumanPose]| -> Vec<f32> {
        places(poses, HumanBone::LeftHand)
            .windows(2)
            .map(|pair| pair[0].distance(pair[1]))
            .collect()
    };
    let fastest =
        |steps: &[f32]| (0..steps.len()).max_by(|one, two| steps[*one].total_cmp(&steps[*two]));
    assert_eq!(fastest(&steps(&poses)), Some(BEAT));
    let is = steps(&after.poses);
    let peak = fastest(&is).expect("the hand moves");
    assert!(peak >= BEAT + 2, "the hand peaks at once, at {peak}");
    assert!(
        is[BEAT] < 0.5 * is[peak],
        "the hand starts at {} of {}",
        is[BEAT],
        is[peak]
    );
}

#[test]
fn mechanical_moves_ease_through_the_same_poses() {
    let poses = waving();
    let after = refined(&poses, &Recipe::neutral().with(Dial::Flow, 1.0));
    assert!(after.before.mechanical > 0.9, "{:?}", after.before);
    assert!(after.after.mechanical < 0.2, "{:?}", after.after);
    let (was, is) = (
        places(&poses, HumanBone::LeftHand),
        places(&after.poses, HumanBone::LeftHand),
    );
    for beat in (BEAT..FRAMES - BEAT).step_by(BEAT) {
        let missed = was[beat].distance(is[beat]);
        assert!(missed < 0.03, "the pose at {beat} is missed by {missed}");
        let step = |at: &[Vec3], frame: usize| at[frame].distance(at[frame + 1]);
        assert!(
            step(&is, beat) < 0.5 * step(&is, beat + BEAT / 2),
            "the hand does not brake at {beat}"
        );
    }
}

#[test]
fn tremble_and_pops_go() {
    let mut poses = trembling();
    let popped = poses.len() / 2;
    bent(&mut poses[popped], HumanBone::LeftUpperArm, Dof::Bend, 1.0);
    let after = refined(&poses, &Recipe::neutral().with(Dial::Steady, 1.0));
    assert!(
        after.after.tremble < 0.5 * after.before.tremble,
        "{:?} becomes {:?}",
        after.before,
        after.after
    );
    let leap = |poses: &[HumanPose]| {
        BODY.local_rotation(HumanBone::LeftUpperArm, &poses[popped])
            .angle_between(BODY.local_rotation(HumanBone::LeftUpperArm, &poses[popped - 1]))
    };
    assert!(leap(&poses) > 0.8);
    assert!(leap(&after.poses) < 0.3, "{}", leap(&after.poses));
}

#[test]
fn dance_keeps_its_choreography() {
    for preset in Preset::ALL {
        let after = refined(&DANCED, &preset.recipe());
        assert!(
            sharpest_turn(&after.poses) < sharpest_turn(&DANCED).max(0.3) * 1.25,
            "{preset:?} adds a jolt of {} to a dance of {}",
            sharpest_turn(&after.poses),
            sharpest_turn(&DANCED)
        );
        for bone in [HumanBone::Head, HumanBone::LeftHand, HumanBone::RightHand] {
            let mut moved: Vec<f32> = places(&DANCED, bone)
                .iter()
                .zip(places(&after.poses, bone))
                .map(|(was, is)| was.distance(is))
                .collect();
            moved.sort_by(f32::total_cmp);
            let usual = moved[moved.len() / 2];
            assert!(usual < 0.06, "{preset:?} moves {bone:?} by {usual}");
        }
    }
}

#[test]
fn short_motions_refine_too() {
    for frames in 1..12 {
        let after = refined(&DANCED[..frames], &Preset::Lively.recipe());
        assert_eq!(after.poses.len(), frames);
        for pose in &after.poses {
            assert!(pose.root_pos.is_finite());
            assert!(pose.muscles.iter().all(|muscle| muscle.is_finite()));
        }
    }
}

#[test]
fn sudden_switches_in_short_motions_ease() {
    for (frames, switch, bone, dof, by) in [
        (5, 2, HumanBone::LeftUpperArm, Dof::Bend, 1.0),
        (8, 4, HumanBone::Head, Dof::Twist, 0.6),
    ] {
        let switched: Vec<HumanPose> = (0..frames)
            .map(|frame| {
                let mut pose = rest();
                if frame >= switch {
                    bent(&mut pose, bone, dof, by);
                }
                pose
            })
            .collect();
        let after = refined(&switched, &Recipe::neutral().with(Dial::Joints, 1.0));
        let (was, is) = (sharpest_turn(&switched), sharpest_turn(&after.poses));
        assert!(
            is < 0.8 * was,
            "{bone:?} turns {is} where it switched by {was}"
        );
    }
}

fn hastiest_step(poses: &[HumanPose], bone: HumanBone) -> f32 {
    places(poses, bone)
        .windows(2)
        .map(|pair| pair[0].distance(pair[1]))
        .fold(0.0, f32::max)
}

#[test]
fn hands_ease_onto_pins_and_touches() {
    let worlds = BODY.fk(&rest());
    let chest = worlds.position(HumanBone::UpperChest) + Vec3::Z * 0.13 * BODY.scale();
    let ahead = Vec3::Z * 0.25 * BODY.scale();
    let folding: Vec<HumanPose> = (0..FRAMES)
        .map(|frame| {
            let nearing = (frame as f32 / FRAMES as f32 * TAU).cos() * 0.5 + 0.5;
            let mut pose = rest();
            pose.root_pos.x += 0.04 * (frame as f32 / 20.0).sin();
            for (arm, side) in [(Limb::LeftArm, 0.05), (Limb::RightArm, -0.05)] {
                let goal = chest + ahead * nearing + Vec3::X * side * BODY.scale();
                let turn = worlds.rotation(arm.chain()[2]);
                reach(&BODY, &mut pose, arm, goal, Some(turn), 1.0);
            }
            pose
        })
        .collect();
    let easing: Vec<[f32; 2]> = (0..FRAMES)
        .map(|frame| [0.0, ((frame as f32 - 60.0) / 20.0).clamp(0.0, 1.0)])
        .collect();
    let recipe = Recipe::neutral()
        .with(Dial::Size, 1.4)
        .with(Dial::Balance, 1.0)
        .with(Dial::Coordination, 1.0);
    let free = vec![[0.0; 2]; FRAMES];
    for pinned in [&free, &easing] {
        let after = held(&folding, pinned, &recipe);
        for bone in [HumanBone::LeftHand, HumanBone::RightHand] {
            let (was, is) = (
                hastiest_step(&folding, bone),
                hastiest_step(&after.poses, bone),
            );
            assert!(
                is < 2.0 * was + EASED_STEP,
                "{bone:?} jumps {is} where it moved {was}"
            );
        }
    }
}

#[test]
fn pinned_hand_stays_put() {
    let mut poses = DANCED.clone();
    let goal = BODY.fk(&rest()).joint(HumanBone::RightHand);
    for pose in &mut poses {
        reach(
            &BODY,
            pose,
            Limb::RightArm,
            goal.position,
            Some(goal.rotation),
            1.0,
        );
    }
    let after = held(
        &poses,
        &vec![[0.0, 1.0]; poses.len()],
        &Preset::Lively.recipe(),
    );
    for (was, is) in places(&poses, HumanBone::RightHand)
        .iter()
        .zip(places(&after.poses, HumanBone::RightHand))
    {
        assert!(
            was.distance(is) < 0.03,
            "the hand leaves its pin by {}",
            was.distance(is)
        );
    }
}
