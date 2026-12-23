use std::f32::consts::TAU;

use animator_body::{Body, Dof, HandPreset, HumanBone, HumanPose, Side, muscle_of, muscles};
use animator_solve::{Finger, smoothstep};
use rikka_model_core::glam::{Quat, Vec3};

use crate::FRAMES_PER_SECOND;
use crate::score::Score;
use crate::series::{box_mean, speeds};

const RESTING_BREATHS: f32 = 0.25;
const EXERTED_BREATHS: f32 = 0.2;
const EXERTED_SPEED: f32 = 1.2;
const EXERTION_WINDOW: usize = 120;
const INHALE: f32 = 0.4;
const BREATH_WHILE_MOVING: f32 = 0.35;

const STILL_WINDOW: usize = 8;
const STILL_SPEED: (f32, f32) = (0.06, 0.45);

const SWAY_HERTZ: [f32; 5] = [0.11, 0.19, 0.31, 0.47, 0.71];

const FLAT_FINGER: f32 = 12.0;
const FLAT_WANDER: f32 = 3.0;
const TENDON: f32 = 0.25;

const BREATHING: [(HumanBone, Dof, f32); 6] = [
    (HumanBone::Spine, Dof::Bend, -0.4),
    (HumanBone::Chest, Dof::Bend, -0.8),
    (HumanBone::UpperChest, Dof::Bend, -0.6),
    (HumanBone::Neck, Dof::Bend, 1.2),
    (HumanBone::LeftShoulder, Dof::Bend, 1.4),
    (HumanBone::RightShoulder, Dof::Bend, 1.4),
];

const SWAYING: [(HumanBone, Dof, f32); 13] = [
    (HumanBone::Spine, Dof::Side, 0.5),
    (HumanBone::Spine, Dof::Bend, 0.4),
    (HumanBone::Chest, Dof::Twist, 0.5),
    (HumanBone::Neck, Dof::Side, 0.6),
    (HumanBone::Head, Dof::Bend, 0.8),
    (HumanBone::Head, Dof::Twist, 1.2),
    (HumanBone::Head, Dof::Side, 0.5),
    (HumanBone::LeftUpperArm, Dof::Bend, 0.6),
    (HumanBone::RightUpperArm, Dof::Bend, 0.6),
    (HumanBone::LeftLowerArm, Dof::Bend, 0.9),
    (HumanBone::RightLowerArm, Dof::Bend, 0.9),
    (HumanBone::LeftHand, Dof::Bend, 1.2),
    (HumanBone::RightHand, Dof::Bend, 1.2),
];
const ROOT_SWAY: Vec3 = Vec3::new(0.005, 0.0, 0.004);
const ROOT_TURN: Vec3 = Vec3::new(0.0, 0.4, 0.3);
const ROOT_CHANNELS: usize = 100;

pub(crate) fn breathe(score: &mut Score<'_>, strength: f32) {
    if strength <= 0.0 {
        return;
    }
    relax_hands(score, strength);
    let speed = body_speed(score);
    let stillness: Vec<f32> = box_mean(&box_mean(&speed, STILL_WINDOW), STILL_WINDOW)
        .into_iter()
        .map(|speed| 1.0 - smoothstep(STILL_SPEED, speed))
        .collect();
    let breath = breath(&speed);
    let body = score.body;
    score.each(|at, pose| {
        let still = stillness[at] * strength;
        let breathing = (BREATH_WHILE_MOVING + (1.0 - BREATH_WHILE_MOVING) * stillness[at])
            * strength
            * breath[at];
        for (bone, dof, degrees) in BREATHING {
            bend(body, pose, bone, dof, degrees * breathing);
        }
        for (channel, (bone, dof, degrees)) in SWAYING.into_iter().enumerate() {
            bend(body, pose, bone, dof, degrees * still * sway(channel, at));
        }
        let wander = |axis: usize| sway(ROOT_CHANNELS + axis, at);
        pose.root_pos += ROOT_SWAY * Vec3::new(wander(0), 0.0, wander(1)) * still;
        let turn = ROOT_TURN * Vec3::new(0.0, wander(2), wander(3)) * still;
        pose.root_rot = (pose.root_rot
            * Quat::from_scaled_axis(turn * std::f32::consts::PI / 180.0))
        .normalize();
    });
}

fn bend(body: &Body, pose: &mut HumanPose, bone: HumanBone, dof: Dof, degrees: f32) {
    if let Some(index) = muscle_of(bone, dof).filter(|_| body.has(bone)) {
        let muscle = &muscles()[index];
        pose.muscles[index] =
            muscle.value(muscle.angle(pose.muscles[index]) + degrees.to_radians());
    }
}

fn body_speed(score: &Score<'_>) -> Vec<f32> {
    let worlds = score.worlds();
    let scale = score.body.scale();
    let watched = [
        HumanBone::Hips,
        HumanBone::Head,
        HumanBone::LeftHand,
        HumanBone::RightHand,
        HumanBone::LeftFoot,
        HumanBone::RightFoot,
    ];
    let mut total = vec![0.0f32; worlds.len()];
    for bone in watched {
        let places: Vec<Vec3> = worlds
            .iter()
            .map(|worlds| worlds.position(bone) / scale)
            .collect();
        for (total, speed) in total.iter_mut().zip(speeds(&places)) {
            *total += speed * FRAMES_PER_SECOND / watched.len() as f32;
        }
    }
    total
}

fn breath(speed: &[f32]) -> Vec<f32> {
    let mut phase = 0.0f32;
    box_mean(speed, EXERTION_WINDOW)
        .into_iter()
        .map(|speed| {
            let exertion = (speed / EXERTED_SPEED).min(1.0);
            phase = (phase + (RESTING_BREATHS + EXERTED_BREATHS * exertion) / FRAMES_PER_SECOND)
                .fract();
            let filled = match phase < INHALE {
                true => smoothstep((0.0, INHALE), phase),
                false => 1.0 - smoothstep((INHALE, 1.0), phase),
            };
            filled - 0.5
        })
        .collect()
}

fn sway(channel: usize, at: usize) -> f32 {
    let seconds = at as f32 / FRAMES_PER_SECOND;
    let mut total = 0.0;
    let mut weights = 0.0;
    for (tone, hertz) in SWAY_HERTZ.into_iter().enumerate() {
        let weight = SWAY_HERTZ[0] / hertz;
        total += weight * (TAU * (hertz * seconds + scattered(channel, tone))).sin();
        weights += weight * weight;
    }
    total / (2.0 * weights).sqrt()
}

fn scattered(channel: usize, tone: usize) -> f32 {
    const GOLDEN: f64 = 0.618_033_988_749_895;
    ((channel * SWAY_HERTZ.len() + tone + 1) as f64 * GOLDEN).fract() as f32
}

fn relax_hands(score: &mut Score<'_>, strength: f32) {
    let rest = *score.body.rest_pose();
    for side in Side::BOTH {
        if !is_forgotten(&score.poses, &rest, side) {
            continue;
        }
        let wrist = muscle_of(side.hand(), Dof::Bend);
        score.each(|_, pose| {
            HandPreset::Relaxed.blend(side, pose, strength);
            let Some(wrist) = wrist else {
                return;
            };
            let extended = muscles()[wrist].angle(pose.muscles[wrist]);
            for finger in finger_bends(side) {
                let muscle = &muscles()[finger];
                let curled = muscle.angle(pose.muscles[finger]) + extended * TENDON * strength;
                pose.muscles[finger] = muscle.value(curled.max(0.0));
            }
        });
    }
}

fn finger_bends(side: Side) -> impl Iterator<Item = usize> {
    let [_thumb, fingers @ ..] = Finger::all(side);
    fingers
        .into_iter()
        .flat_map(|finger| finger.bones())
        .filter_map(|bone| muscle_of(bone, Dof::Bend))
}

fn is_forgotten(poses: &[HumanPose], rest: &HumanPose, side: Side) -> bool {
    finger_bends(side).all(|finger| {
        let muscle = &muscles()[finger];
        let angles = poses.iter().map(|pose| muscle.angle(pose.muscles[finger]));
        let (low, high) = angles.fold((f32::MAX, f32::MIN), |(low, high), angle| {
            (low.min(angle), high.max(angle))
        });
        let resting = muscle.angle(rest.muscles[finger]);
        let wander = FLAT_WANDER.to_radians();
        let flat = FLAT_FINGER.to_radians();
        high - low <= wander
            && ((low - resting).abs() <= wander || low.abs().max(high.abs()) <= flat)
    })
}
