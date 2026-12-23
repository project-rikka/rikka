use animator_body::{
    Body, Dof, HumanBone, HumanPose, Side, Worlds, muscle_of, muscles, rotation_vector,
};
use animator_solve::reach;
use rikka_model_core::glam::{Quat, Vec3};

use crate::score::{Score, turn_in_world};
use crate::series::{Spline, Value, box_mean};

const TRUNK: [Link; 3] = [
    Link::new(HumanBone::Spine, 0.50, 0.45, 0.20),
    Link::new(HumanBone::Chest, 0.30, 0.30, 0.40),
    Link::new(HumanBone::UpperChest, 0.20, 0.25, 0.40),
];
const NECK: [Link; 2] = [
    Link::new(HumanBone::Neck, 0.45, 0.50, 0.55),
    Link::new(HumanBone::Head, 0.55, 0.50, 0.45),
];

const ARM_HANGS_FREE: f32 = 30.0;
const RAISE_PER_DEGREE: f32 = 0.2;
const MOST_RAISED: f32 = 22.0;
const FORWARD: f32 = 8.0;
const ACROSS: f32 = 6.0;

const SWAY_HERTZ: f32 = 0.5;
const STABLE_SHARE: f32 = 0.55;
const STABLE_WINDOW: usize = 20;
const STEADY_HEAD: f32 = 1e-5;
const NECK_SHARE: f32 = 0.4;

struct Link {
    bone: HumanBone,
    shares: Vec3,
}

impl Link {
    const fn new(bone: HumanBone, bend: f32, side: f32, twist: f32) -> Self {
        Self {
            bone,
            shares: Vec3::new(bend, twist, side),
        }
    }
}

pub(crate) fn coordinate(score: &mut Score<'_>, strength: f32) {
    if strength <= 0.0 {
        return;
    }
    let body = score.body;
    let hands = score.worlds();
    score.each(|at, pose| {
        share_turn(body, pose, &TRUNK, strength);
        share_turn(body, pose, &NECK, strength);
        for side in Side::BOTH {
            raise_shoulder(body, pose, &hands[at], side, strength);
        }
    });
    steady_head(score, strength);
}

fn share_turn(body: &Body, pose: &mut HumanPose, chain: &[Link], strength: f32) {
    let present: Vec<&Link> = chain.iter().filter(|link| body.has(link.bone)).collect();
    let Some((last, leading)) = present.split_last() else {
        return;
    };
    if leading.is_empty() {
        return;
    }
    let locals: Vec<Quat> = present
        .iter()
        .map(|link| body.local_rotation(link.bone, pose))
        .collect();
    let whole: Quat = locals.iter().copied().product();
    let turn = rotation_vector(whole);
    let effort: f32 = locals
        .iter()
        .map(|local| rotation_vector(*local).length())
        .sum();
    if effort <= f32::EPSILON {
        return;
    }
    let amount = strength * (turn.length() / effort).min(1.0).powi(2);
    let total: Vec3 = present.iter().map(|link| link.shares).sum();
    let mut carried = Quat::IDENTITY;
    for (link, local) in leading.iter().zip(&locals) {
        let ideal = Quat::from_scaled_axis(turn * link.shares / total);
        body.set_local_rotation(link.bone, local.toward(ideal, amount), pose);
        carried *= body.local_rotation(link.bone, pose);
    }
    body.set_local_rotation(last.bone, (carried.inverse() * whole).normalize(), pose);
}

fn raise_shoulder(body: &Body, pose: &mut HumanPose, hands: &Worlds, side: Side, strength: f32) {
    let shoulder = side.shoulder();
    let [upper, _, hand] = side.arm().chain();
    let (Some(lift), Some(push)) = (
        muscle_of(shoulder, Dof::Bend),
        muscle_of(shoulder, Dof::Side),
    ) else {
        return;
    };
    let Some(trunk) = body.parent(shoulder).filter(|_| body.has(shoulder)) else {
        return;
    };
    let worlds = body.fk(pose);
    let arm = worlds.rotation(trunk).inverse() * worlds.rotation(upper) * body.direction(upper);
    let outward = body.direction(upper).x.signum();
    let raised = (-arm.y).clamp(-1.0, 1.0).acos().to_degrees();
    let due_lift = ((raised - ARM_HANGS_FREE).max(0.0) * RAISE_PER_DEGREE).min(MOST_RAISED);
    let due_push = FORWARD * arm.z.max(0.0) + ACROSS * (-arm.x * outward).max(0.0);
    let rest = body.rest_pose();
    let mut moved = false;
    for (index, due) in [(lift, due_lift), (push, due_push)] {
        let muscle = &muscles()[index];
        let own = muscle.angle(pose.muscles[index]);
        let from_rest = own - muscle.angle(rest.muscles[index]);
        let missing = (due.to_radians() - from_rest).clamp(0.0, due.to_radians());
        if missing > 0.0 {
            pose.muscles[index] = muscle.value(own + missing * strength);
            moved = true;
        }
    }
    if moved {
        let hand = hands.joint(hand);
        reach(
            body,
            pose,
            side.arm(),
            hand.position,
            Some(hand.rotation),
            1.0,
        );
    }
}

fn steady_head(score: &mut Score<'_>, strength: f32) {
    let body = score.body;
    let Some(chest) = body
        .parent(HumanBone::Neck)
        .filter(|_| body.has(HumanBone::Neck) && body.has(HumanBone::Head))
    else {
        return;
    };
    let worlds = score.worlds();
    let slow = Spline::low_pass(worlds.len(), SWAY_HERTZ);
    let sway = |bone: HumanBone| -> Vec<Vec3> {
        let turns: Vec<Quat> = worlds.iter().map(|worlds| worlds.rotation(bone)).collect();
        Value::smoothed(&slow, &turns)
            .into_iter()
            .zip(&turns)
            .map(|(slow, turn)| rotation_vector(*turn * slow.inverse()))
            .collect()
    };
    let (chest, head) = (sway(chest), sway(HumanBone::Head));
    let shared: Vec<f32> = chest
        .iter()
        .zip(&head)
        .map(|(one, two)| one.dot(*two))
        .collect();
    let power: Vec<f32> = chest.iter().map(|sway| sway.length_squared()).collect();
    let excess: Vec<f32> = box_mean(&shared, STABLE_WINDOW)
        .iter()
        .zip(box_mean(&power, STABLE_WINDOW))
        .map(|(shared, power)| match power > STEADY_HEAD {
            true => (shared / power - STABLE_SHARE).clamp(0.0, 1.0 - STABLE_SHARE),
            false => 0.0,
        })
        .collect();
    let excess = box_mean(&excess, STABLE_WINDOW);
    score.each(|at, pose| {
        let against = -chest[at] * excess[at] * strength;
        for (bone, share) in [
            (HumanBone::Neck, NECK_SHARE),
            (HumanBone::Head, 1.0 - NECK_SHARE),
        ] {
            let by = Quat::from_scaled_axis(against * share);
            turn_in_world(body, &worlds[at], pose, bone, by);
        }
    });
}
