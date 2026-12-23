use std::f32::consts::TAU;

use animator_body::{Body, HumanBone, Side, Worlds, rotation_vector};
use animator_solve::Finger;
use rikka_model_core::glam::{Quat, Vec3};

use crate::score::{Score, turn_in_world, turns_of};
use crate::series::{Spline, Value, box_mean, softly_capped};
use crate::{FRAMES_PER_SECOND, HUMAN_HIPS, PARALLEL};

const SUBSTEPS: usize = 4;
const FELT_HERTZ: f32 = 5.0;
const OWN_HERTZ: f32 = 2.0;
const WINDOW: usize = 15;
const GYRATION: f32 = 1.33;
const PARENT_PULL: f32 = 0.5;
const STILL: f32 = 1e-5;

struct Hanging {
    bone: HumanBone,
    hertz: f32,
    damping: f32,
    lever: f32,
    most: f32,
}

fn hanging(body: &Body) -> Vec<Hanging> {
    let part = |bone, hertz, damping, lever, most: f32| Hanging {
        bone,
        hertz,
        damping,
        lever,
        most: most.to_radians(),
    };
    let mut parts = vec![
        part(HumanBone::Neck, 3.8, 0.7, 0.18, 3.0),
        part(HumanBone::Head, 4.0, 0.7, 0.14, 4.0),
    ];
    for side in Side::BOTH {
        let [_, lower, hand] = side.arm().chain();
        parts.push(part(lower, 5.0, 0.7, 0.25, 5.0));
        parts.push(part(hand, 4.5, 0.5, 0.1, 14.0));
        let [_thumb, fingers @ ..] = Finger::all(side);
        parts.extend(fingers.map(|finger| {
            let [base, ..] = finger.bones();
            part(base, 5.0, 0.6, 0.06, 9.0)
        }));
    }
    parts.retain(|part| body.has(part.bone));
    parts
}

pub(crate) fn drag(
    score: &mut Score<'_>,
    freedom: impl Fn(HumanBone, usize) -> f32 + Sync,
    strength: f32,
) {
    if strength <= 0.0 {
        return;
    }
    let body = score.body;
    let worlds = score.worlds();
    let spline = Spline::low_pass(score.len(), FELT_HERTZ);
    let own = Spline::low_pass(score.len(), OWN_HERTZ);
    let parts = hanging(body);
    let swings = PARALLEL.map(&parts, |part| {
        let swings = part.swings(body, &worlds, &spline);
        let turns = turns_of(body, &score.poses, part.bone);
        quieted(&swings, &turns, &own)
    });
    score.each(|at, pose| {
        for (part, swings) in parts.iter().zip(&swings) {
            let by = Quat::from_scaled_axis(swings[at] * strength * freedom(part.bone, at));
            turn_in_world(body, &worlds[at], pose, part.bone, by);
        }
    });
}

impl Hanging {
    fn swings(&self, body: &Body, worlds: &[Worlds], spline: &Spline) -> Vec<Vec3> {
        let to_metres = HUMAN_HIPS / body.scale();
        let joints: Vec<Vec3> = worlds
            .iter()
            .map(|worlds| worlds.position(self.bone) * to_metres)
            .collect();
        let pulls = second_differences(&Value::smoothed(spline, &joints));
        let spins = body.parent(self.bone).map_or_else(
            || vec![Vec3::ZERO; worlds.len()],
            |parent| {
                let turns: Vec<Quat> = worlds
                    .iter()
                    .map(|worlds| worlds.rotation(parent))
                    .collect();
                spin_changes(&Value::smoothed(spline, &turns))
            },
        );
        let pitch = TAU * self.hertz;
        let step = 1.0 / (FRAMES_PER_SECOND * SUBSTEPS as f32);
        let (mut swing, mut speed) = (Vec3::ZERO, Vec3::ZERO);
        worlds
            .iter()
            .zip(pulls.iter().zip(&spins))
            .map(|(worlds, (pull, spin))| {
                let along = worlds.rotation(self.bone) * body.direction(self.bone);
                let drive = along.cross(-*pull) / (GYRATION * self.lever) - *spin * PARENT_PULL;
                for _ in 0..SUBSTEPS {
                    speed +=
                        (drive - swing * (pitch * pitch) - speed * (2.0 * self.damping * pitch))
                            * step;
                    swing += speed * step;
                }
                softly_capped(swing, self.most)
            })
            .collect()
    }
}

fn second_differences(points: &[Vec3]) -> Vec<Vec3> {
    let last = points.len() - 1;
    let rate = FRAMES_PER_SECOND * FRAMES_PER_SECOND;
    (0..points.len())
        .map(|at| match at == 0 || at == last {
            true => Vec3::ZERO,
            false => (points[at - 1] + points[at + 1] - points[at] * 2.0) * rate,
        })
        .collect()
}

fn spin_changes(turns: &[Quat]) -> Vec<Vec3> {
    let last = turns.len() - 1;
    let rate = FRAMES_PER_SECOND * FRAMES_PER_SECOND;
    let spin = |at: usize| rotation_vector(turns[at + 1] * turns[at].inverse());
    (0..turns.len())
        .map(|at| match at == 0 || at == last {
            true => Vec3::ZERO,
            false => (spin(at) - spin(at - 1)) * rate,
        })
        .collect()
}

fn quieted(swings: &[Vec3], turns: &[Quat], own: &Spline) -> Vec<Vec3> {
    let power = |sizes: Vec<f32>| {
        let squares: Vec<f32> = sizes.into_iter().map(|size| size * size).collect();
        box_mean(&box_mean(&squares, WINDOW), WINDOW)
    };
    let added = power(swings.iter().map(|swing| swing.length()).collect());
    let present = power(
        Value::smoothed(own, turns)
            .into_iter()
            .zip(turns)
            .map(|(smooth, turn)| Value::apart(smooth, *turn))
            .collect(),
    );
    swings
        .iter()
        .zip(added.iter().zip(&present))
        .map(|(swing, (added, present))| {
            *swing * ((added + STILL * STILL) / (added + present + STILL * STILL))
        })
        .collect()
}
