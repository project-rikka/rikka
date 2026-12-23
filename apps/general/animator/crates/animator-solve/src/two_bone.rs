use std::f32::consts::{PI, TAU};

use animator_body::{
    Body, Dof, HumanBone, HumanPose, Limb, Muscle, Worlds, arc, muscle_of, muscles, muscles_of,
    twist_about,
};
use rikka_model_core::glam::{Quat, Vec3};

use crate::dls::Solver;
use crate::effector::Goal;
use crate::turns::parent_turn;

const LIMIT_SLACK: f32 = 1e-3;
const CONVERGED: f32 = 1e-5;
const TWIST_SEARCH: f32 = 0.6;
const TWIST_STEPS: usize = 16;
const TWIST_RELUCTANCE: f32 = 0.1;
const FOLLOW_PASSES: usize = 3;
const POLISHED: f32 = 1e-4;
const POLISH_ITERATIONS: usize = 12;

struct Folded {
    span: Vec3,
    upper: f32,
    lower: f32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Tip {
    pub(crate) limb: Limb,
    pub(crate) grip: Vec3,
    pub(crate) goal: Vec3,
    pub(crate) turn: Option<Quat>,
}

pub fn reach(
    body: &Body,
    pose: &mut HumanPose,
    limb: Limb,
    goal_position: Vec3,
    goal_rotation: Option<Quat>,
    weight: f32,
) {
    let weight = weight.clamp(0.0, 1.0);
    if weight <= 0.0 {
        return;
    }
    let before = *pose;
    let mut solved = *pose;
    let worlds = body.fk(&solved);
    solve(
        body,
        &mut solved,
        &worlds,
        limb,
        goal_position,
        goal_rotation,
    );
    for bone in limb.chain() {
        for index in muscles_of(bone) {
            pose.muscles[index] =
                before.muscles[index] + (solved.muscles[index] - before.muscles[index]) * weight;
        }
    }
}

pub(crate) fn follow(
    body: &Body,
    pose: &mut HumanPose,
    tip: Tip,
    around: &HumanPose,
    limits: bool,
) {
    let [upper, lower, end] = tip.limb.chain();
    if !(body.has(upper) && body.has(lower) && body.has(end)) {
        return;
    }
    let range = |angles: (f32, f32), value: f32| (angles.0.min(value), angles.1.max(value));
    let start_bend = muscle_of(lower, Dof::Bend)
        .map_or(0.0, |index| muscles()[index].angle(around.muscles[index]));
    let mut reachable = false;
    for _ in 0..FOLLOW_PASSES {
        let worlds = body.fk(pose);
        let root = worlds.position(upper);
        let Some(direction) = (tip.goal - root).try_normalize() else {
            break;
        };
        let reach = tip.goal.distance(root);
        let Some(folded) = fold(body, pose, [upper, lower, end], tip.grip, reach, |muscle| {
            range(muscle.angles(limits), start_bend)
        }) else {
            break;
        };
        reachable = reach <= folded.upper + folded.lower;
        let upper_rotation = worlds.rotation(upper);
        let aimed = arc(upper_rotation * folded.span, direction) * upper_rotation;
        let parent = parent_turn(body, &worlds, upper);
        body.set_local_rotation(upper, (parent.inverse() * aimed).normalize(), pose);
        body.clamp_around(pose, around, limits);
    }
    if reachable {
        polish(body, pose, tip, around, limits);
    }
    if let Some(turn) = tip.turn {
        orient(body, pose, lower, end, turn.normalize());
        body.clamp_around(pose, around, limits);
    }
}

fn polish(body: &Body, pose: &mut HumanPose, tip: Tip, around: &HumanPose, limits: bool) {
    let [upper, lower, end] = tip.limb.chain();
    let miss = body.fk(pose).point(end, tip.grip).distance(tip.goal);
    if miss <= POLISHED * body.scale() {
        return;
    }
    let variables = muscles_of(upper)
        .chain(muscle_of(lower, Dof::Bend))
        .collect();
    let goals = [Goal::Place {
        bone: end,
        local: tip.grip,
        target: tip.goal,
    }];
    *pose = Solver::new(variables).solve(body, *pose, around, &goals, limits, POLISH_ITERATIONS);
}

fn solve(
    body: &Body,
    pose: &mut HumanPose,
    worlds: &Worlds,
    limb: Limb,
    goal: Vec3,
    turn: Option<Quat>,
) {
    let [upper, lower, end] = limb.chain();
    if !(body.has(upper) && body.has(lower) && body.has(end)) {
        return;
    }
    place(body, pose, worlds, [upper, lower, end], goal);
    if let Some(turn) = turn {
        orient(body, pose, lower, end, turn.normalize());
    }
}

fn fold(
    body: &Body,
    pose: &mut HumanPose,
    [_, lower, end]: [HumanBone; 3],
    grip: Vec3,
    distance: f32,
    range: impl Fn(&Muscle) -> (f32, f32),
) -> Option<Folded> {
    let (axis, bend) = body
        .axis(lower, Dof::Bend)
        .zip(muscle_of(lower, Dof::Bend))?;
    let bend_muscle = muscles()[bend];
    let current = bend_muscle.angle(pose.muscles[bend]);
    let unbent = Quat::from_axis_angle(axis, current).inverse() * body.local_rotation(lower, pose);
    let upper_offset = body.offset(lower);
    let lower_offset = unbent * (body.offset(end) + body.local_rotation(end, pose) * grip);
    let (upper, lower) = (upper_offset.length(), lower_offset.length());
    let reachable = distance.clamp((upper - lower).abs(), upper + lower);
    let angle = bent(
        upper_offset,
        lower_offset,
        axis,
        reachable,
        current,
        range(&bend_muscle),
    );
    pose.muscles[bend] = bend_muscle.value(angle);
    Some(Folded {
        span: upper_offset + Quat::from_axis_angle(axis, angle) * lower_offset,
        upper,
        lower,
    })
}

fn place(
    body: &Body,
    pose: &mut HumanPose,
    worlds: &Worlds,
    [upper, lower, end]: [HumanBone; 3],
    goal: Vec3,
) {
    let root = worlds.position(upper);
    let toward = goal - root;
    let Some(direction) = toward.try_normalize() else {
        return;
    };
    let bent = muscle_of(lower, Dof::Bend)
        .map_or(0.0, |index| muscles()[index].angle(pose.muscles[index]));
    let Some(folded) = fold(
        body,
        pose,
        [upper, lower, end],
        Vec3::ZERO,
        toward.length(),
        |muscle| {
            let (low, high) = muscle.angles(true);
            (low.min(bent), high.max(bent))
        },
    ) else {
        return;
    };
    let rotation = worlds.rotation(upper);
    let aimed = arc(rotation * folded.span, direction) * rotation;
    let parent = parent_turn(body, worlds, upper).inverse();
    body.set_local_rotation(upper, parent * aimed, pose);
}

fn bent(upper: Vec3, lower: Vec3, axis: Vec3, reach: f32, current: f32, limits: (f32, f32)) -> f32 {
    let along = axis * lower.dot(axis);
    let flat = lower - along;
    let normal = axis.cross(flat);
    let cosine_part = upper.dot(flat);
    let sine_part = upper.dot(normal);
    let amplitude = cosine_part.hypot(sine_part);
    if amplitude <= f32::EPSILON {
        return current;
    }
    let need =
        (reach * reach - upper.length_squared() - lower.length_squared()) * 0.5 - upper.dot(along);
    let phase = sine_part.atan2(cosine_part);
    let opening = (need / amplitude).clamp(-1.0, 1.0).acos();
    let (low, high) = limits;
    let outside = |angle: f32| {
        let beyond = (low - angle).max(angle - high);
        match beyond > LIMIT_SLACK {
            true => beyond,
            false => 0.0,
        }
    };
    let rank = |angle: f32| (outside(angle), (angle - current).abs(), -angle);
    let (one, other) = (wrapped(phase + opening), wrapped(phase - opening));
    let chosen = match rank(one).partial_cmp(&rank(other)) {
        Some(std::cmp::Ordering::Greater) => other,
        _ => one,
    };
    chosen.clamp(low, high)
}

fn wrapped(angle: f32) -> f32 {
    (angle + PI).rem_euclid(TAU) - PI
}

pub(crate) fn orient(
    body: &Body,
    pose: &mut HumanPose,
    lower: HumanBone,
    end: HumanBone,
    turn: Quat,
) {
    let carried = match body
        .axis(lower, Dof::Twist)
        .zip(muscle_of(lower, Dof::Twist))
    {
        Some((axis, index)) => {
            let muscle = muscles()[index];
            let current = muscle.angle(pose.muscles[index]);
            let untwisted =
                body.fk(pose).rotation(lower) * Quat::from_axis_angle(axis, current).inverse();
            let estimate = twist_about(untwisted.inverse() * turn, axis);
            let mut scratch = *pose;
            let mut cost = |twist: f32| {
                let carried = untwisted * Quat::from_axis_angle(axis, twist);
                body.set_local_rotation(end, carried.inverse() * turn, &mut scratch);
                let miss = (carried * body.local_rotation(end, &scratch)).angle_between(turn);
                miss + TWIST_RELUCTANCE * (twist - current).abs()
            };
            let mut best = (cost(current) - CONVERGED, current);
            for around in [current, current + wrapped(estimate - current)] {
                let twist = settle(&mut cost, around - TWIST_SEARCH, around + TWIST_SEARCH);
                let found = (cost(twist), twist);
                if found.0 < best.0 {
                    best = found;
                }
            }
            pose.muscles[index] = muscle.value(best.1);
            untwisted * Quat::from_axis_angle(axis, best.1)
        }
        None => body.fk(pose).rotation(lower),
    };
    body.set_local_rotation(end, carried.inverse() * turn, pose);
}

fn settle(cost: &mut impl FnMut(f32) -> f32, low: f32, high: f32) -> f32 {
    let ratio = (5f32.sqrt() - 1.0) * 0.5;
    let (mut low, mut high) = (low, high);
    let mut left = high - (high - low) * ratio;
    let mut right = low + (high - low) * ratio;
    let (mut at_left, mut at_right) = (cost(left), cost(right));
    for _ in 0..TWIST_STEPS {
        if at_left < at_right {
            high = right;
            right = left;
            at_right = at_left;
            left = high - (high - low) * ratio;
            at_left = cost(left);
        } else {
            low = left;
            left = right;
            at_left = at_right;
            right = low + (high - low) * ratio;
            at_right = cost(right);
        }
    }
    (low + high) * 0.5
}
