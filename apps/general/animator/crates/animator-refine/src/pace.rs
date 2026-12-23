use animator_body::{Body, HumanBone, HumanPose, Side, arc};
use animator_solve::{parent_turn, smoothstep};
use rikka_model_core::glam::{Quat, Vec3};

use crate::score::{joint_bones, reworked, turn_in_world, turns_of};
use crate::series::{Spline, Value, aligned, spans};
use crate::{FRAMES_PER_WORKER, PARALLEL};

const BELL_PEAK: f32 = 1.875;
const LONGEST: usize = 16;
const GAP_STIFFNESS: f64 = 1e-3;
const FEWEST_KNOWN: usize = 3;
const UNCHANGED: f32 = 1e-3;
const SOURCE_REACH: usize = 3;
const SOURCE_SHARE: f32 = 1.3;
const SOURCE_ROOM: f32 = 0.14;

fn fastest(bone: HumanBone) -> f32 {
    use HumanBone as B;
    let degrees: f32 = match bone {
        B::Spine | B::Chest | B::UpperChest | B::LeftShoulder | B::RightShoulder => 14.0,
        B::Neck => 16.0,
        B::Head => 20.0,
        B::Hips => 24.0,
        B::LeftUpperLeg | B::RightUpperLeg => 26.0,
        B::LeftFoot | B::RightFoot | B::LeftToes | B::RightToes => 28.0,
        B::LeftUpperArm | B::RightUpperArm => 34.0,
        B::LeftLowerLeg | B::RightLowerLeg => 36.0,
        _ => 44.0,
    };
    degrees.to_radians()
}

struct Wrist {
    lower: HumanBone,
    hand: HumanBone,
    from_elbow: Vec<Quat>,
}

pub(crate) fn pace(body: &Body, poses: &mut [HumanPose], strength: f32) {
    if strength <= 0.0 {
        return;
    }
    let steps = poses.len().saturating_sub(1);
    let paced =
        |turns: &[Quat], bone: HumanBone| bridged(turns, &vec![fastest(bone); steps], strength);
    let wrists = Side::BOTH.map(|side| {
        let [_, lower, hand] = side.arm().chain();
        let turns: Vec<Quat> = poses
            .iter()
            .map(|pose| from_elbow(body, pose, lower, hand))
            .collect();
        let turns = aligned(&turns);
        Wrist {
            lower,
            hand,
            from_elbow: paced(&turns, hand).unwrap_or(turns),
        }
    });
    let bones: Vec<HumanBone> = joint_bones(body)
        .filter(|bone| wrists.iter().all(|wrist| wrist.hand != *bone))
        .collect();
    reworked(body, poses, &bones, |_, bone, turns| paced(&turns, bone));
    PARALLEL.grain(FRAMES_PER_WORKER).fill(poses, |at, pose| {
        for wrist in &wrists {
            let (lower, hand, goal) = (wrist.lower, wrist.hand, wrist.from_elbow[at]);
            if from_elbow(body, pose, lower, hand).angle_between(goal) > UNCHANGED {
                let turn = body.local_rotation(lower, pose).inverse() * goal;
                body.set_local_rotation(hand, turn.normalize(), pose);
            }
        }
    });
}

fn from_elbow(body: &Body, pose: &HumanPose, lower: HumanBone, hand: HumanBone) -> Quat {
    body.local_rotation(lower, pose) * body.local_rotation(hand, pose)
}

fn calmed(body: &Body, source: &[HumanPose], bone: HumanBone, turns: &[Quat]) -> Option<Vec<Quat>> {
    bridged(turns, &bearable(&turns_of(body, source, bone)), 1.0)
}

fn is_of_an_arm(bone: HumanBone) -> bool {
    Side::BOTH
        .into_iter()
        .any(|side| side.arm().chain().contains(&bone) || side.finger_bones().contains(&bone))
}

pub(crate) fn calm_body(body: &Body, source: &[HumanPose], poses: &mut [HumanPose]) {
    let legs = Side::BOTH.map(|side| side.leg().chain());
    for [upper, lower, foot] in legs {
        if let Some(turns) = calmed(body, source, lower, &turns_of(body, poses, lower)) {
            PARALLEL.grain(FRAMES_PER_WORKER).fill(poses, |at, pose| {
                bend_knee(body, pose, [upper, lower, foot], turns[at]);
            });
        }
    }
    let bones: Vec<HumanBone> = joint_bones(body)
        .filter(|bone| {
            *bone != HumanBone::Hips
                && !is_of_an_arm(*bone)
                && legs
                    .iter()
                    .all(|[upper, lower, _]| upper != bone && lower != bone)
        })
        .collect();
    reworked(body, poses, &bones, |_, bone, turns| {
        calmed(body, source, bone, &turns)
    });
}

pub(crate) fn calm_arms(
    body: &Body,
    source: &[HumanPose],
    poses: &mut [HumanPose],
    freedom: impl Fn(HumanBone, usize) -> f32 + Sync,
) {
    let bones: Vec<HumanBone> = joint_bones(body)
        .filter(|bone| is_of_an_arm(*bone))
        .collect();
    reworked(body, poses, &bones, |_, bone, turns| {
        let calmed = calmed(body, source, bone, &turns)?;
        let turns = turns.iter().zip(calmed).enumerate();
        Some(
            turns
                .map(|(at, (turn, calmed))| turn.toward(calmed, freedom(bone, at)))
                .collect(),
        )
    });
}

fn bend_knee(body: &Body, pose: &mut HumanPose, [upper, lower, foot]: [HumanBone; 3], turn: Quat) {
    if body.local_rotation(lower, pose).angle_between(turn) <= UNCHANGED {
        return;
    }
    let ankle = body.fk(pose).joint(foot);
    body.set_local_rotation(lower, turn, pose);
    let worlds = body.fk(pose);
    let hip = worlds.position(upper);
    let from_hip = |place: Vec3| (place - hip).normalize_or(Vec3::NEG_Y);
    let aim = arc(from_hip(worlds.position(foot)), from_hip(ankle.position));
    turn_in_world(body, &worlds, pose, upper, aim);
    let shin = parent_turn(body, &body.fk(pose), foot);
    body.set_local_rotation(foot, (shin.inverse() * ankle.rotation).normalize(), pose);
}

fn bearable(source: &[Quat]) -> Vec<f32> {
    let steps = turned(source);
    (0..steps.len())
        .map(|at| {
            let near = at.saturating_sub(SOURCE_REACH)..(at + SOURCE_REACH + 1).min(steps.len());
            steps[near].iter().copied().fold(0.0, f32::max) * SOURCE_SHARE + SOURCE_ROOM
        })
        .collect()
}

fn turned(turns: &[Quat]) -> Vec<f32> {
    turns
        .windows(2)
        .map(|pair| pair[0].apart(pair[1]))
        .collect()
}

fn bridged(turns: &[Quat], limits: &[f32], strength: f32) -> Option<Vec<Quat>> {
    let steps = turned(turns);
    let mut open = vec![false; turns.len()];
    for hasty in spans(steps.len(), |at| steps[at] > limits[at]) {
        let whole: f32 = steps[hasty.clone()].iter().sum();
        let needed = (BELL_PEAK * whole / limits[hasty.start]).ceil() as usize;
        let wider = needed.min(LONGEST).saturating_sub(hasty.len()).div_ceil(2);
        let last = (hasty.end + wider).min(turns.len() - 1);
        open[(hasty.start.saturating_sub(wider) + 1).min(last)..last].fill(true);
    }
    if !open.contains(&true) {
        return None;
    }
    let bridge = bridge(turns, &open);
    Some(
        turns
            .iter()
            .zip(bridge)
            .zip(&open)
            .map(|((turn, bridge), open)| match open {
                true => turn.toward(bridge, strength),
                false => *turn,
            })
            .collect(),
    )
}

fn bridge(turns: &[Quat], open: &[bool]) -> Vec<Quat> {
    let known = open.iter().filter(|open| !**open).count();
    if known < FEWEST_KNOWN {
        let last = turns.len() - 1;
        return (0..turns.len())
            .map(|at| turns[0].toward(turns[last], smoothstep((0.0, last as f32), at as f32)))
            .collect();
    }
    let weights = open
        .iter()
        .map(|open| if *open { 0.0 } else { 1.0 })
        .collect();
    Value::smoothed(&Spline::new(weights, GAP_STIFFNESS), turns)
}

pub(crate) fn hastes(body: &Body, poses: &[HumanPose]) -> Vec<bool> {
    let bones: Vec<HumanBone> = joint_bones(body).collect();
    let hasty = PARALLEL.map(&bones, |bone| {
        let fastest = fastest(*bone);
        turned(&turns_of(body, poses, *bone))
            .into_iter()
            .map(|step| step > fastest)
            .collect::<Vec<bool>>()
    });
    (0..poses.len())
        .map(|at| hasty.iter().any(|hasty| hasty.get(at) == Some(&true)))
        .collect()
}
