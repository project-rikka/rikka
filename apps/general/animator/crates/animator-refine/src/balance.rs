use std::ops::Range;

use animator_body::{Body, HumanBone, HumanPose, Side, Worlds};
use animator_solve::{Band, smoothstep};
use rikka_model_core::glam::{Quat, Vec2, Vec3, Vec3Swizzles};

use crate::contact::{Contacts, Point};
use crate::ground::{LEAST_LEAP, rises};
use crate::score::{Score, turn_in_world};
use crate::series::{Spline, Value, add_jerk};
use crate::{FRAMES_PER_SECOND, GRAVITY};

const HEAVY_HERTZ: f32 = 3.0;
const FOOT_ROOM: f32 = 0.04;
const ROUNDS: usize = 3;
const CARRIED: f64 = 0.85;
const RESERVE: f64 = 0.05;
const SHIFT_STIFFNESS: f64 = 2000.0;
const FARTHEST_SHIFT: f32 = 0.06;
const COUNTER_LEAN: f32 = 0.45;
const LEVEL_HEAD: f32 = 0.7;

const LIKE_A_FALL: (f32, f32) = (0.2, 0.5);

const TRUNK_MASSES: [(HumanBone, f32); 4] = [
    (HumanBone::Hips, 0.1247),
    (HumanBone::Spine, 0.1465),
    (HumanBone::UpperChest, 0.1545),
    (HumanBone::Head, 0.0668),
];
const ARM_MASSES: [(f32, f32); 3] = [(0.0255, 0.5754), (0.0138, 0.4559), (0.0056, 0.0)];
const LEG_MASSES: [(f32, f32); 3] = [(0.1478, 0.3612), (0.0481, 0.4416), (0.0129, 0.0)];

fn mass_centre(body: &Body, worlds: &Worlds) -> Vec3 {
    let mut centre: Vec3 = TRUNK_MASSES
        .iter()
        .map(|(bone, mass)| worlds.position(*bone) * *mass)
        .sum();
    for side in Side::BOTH {
        for (limb, masses) in [(side.arm(), ARM_MASSES), (side.leg(), LEG_MASSES)] {
            let joints = limb.chain().map(|bone| worlds.position(bone));
            for (at, (mass, along)) in masses.into_iter().enumerate() {
                let next = joints[(at + 1).min(joints.len() - 1)];
                centre += joints[at].lerp(next, along) * mass;
            }
        }
    }
    centre / body.scale()
}

fn trailing(height: f32) -> f64 {
    f64::from(height / GRAVITY * FRAMES_PER_SECOND * FRAMES_PER_SECOND)
}

fn supports(body: &Body, worlds: &[Worlds], contacts: &Contacts) -> Vec<Vec<Vec2>> {
    let mut supports = vec![Vec::with_capacity(4); worlds.len()];
    for side in Side::BOTH {
        for point in Point::BOTH {
            for stand in contacts.stands(side, point) {
                for at in stand.frames.clone() {
                    supports[at].push(point.place(body, &worlds[at], side).xz());
                }
            }
        }
    }
    supports
}

fn way_back(support: &[Vec2], pressure: Vec2) -> Vec2 {
    let turns = |a: Vec2, b: Vec2, c: Vec2| (b - a).perp_dot(c - a);
    let mut nearest = support[0];
    for (at, one) in support.iter().enumerate() {
        for (offset, two) in support[at..].iter().enumerate() {
            let along = *two - *one;
            let share = match along.length_squared() > f32::EPSILON {
                true => ((pressure - *one).dot(along) / along.length_squared()).clamp(0.0, 1.0),
                false => 0.0,
            };
            let place = *one + along * share;
            if place.distance_squared(pressure) < nearest.distance_squared(pressure) {
                nearest = place;
            }
            for three in &support[at + offset..] {
                let sides = [
                    turns(*one, *two, pressure),
                    turns(*two, *three, pressure),
                    turns(*three, *one, pressure),
                ];
                let inside =
                    sides.iter().all(|side| *side > 0.0) || sides.iter().all(|side| *side < 0.0);
                if inside {
                    return Vec2::ZERO;
                }
            }
        }
    }
    let way = nearest - pressure;
    way * (1.0 - FOOT_ROOM / way.length().max(FOOT_ROOM))
}

struct Weight {
    centre: Vec<Vec2>,
    trailing: Vec<f64>,
}

impl Weight {
    fn new(body: &Body, worlds: &[Worlds]) -> Self {
        let centres: Vec<Vec3> = worlds
            .iter()
            .map(|worlds| mass_centre(body, worlds))
            .collect();
        let centres = Vec3::smoothed(&Spline::low_pass(centres.len(), HEAVY_HERTZ), &centres);
        Self {
            centre: centres.iter().map(|centre| centre.xz()).collect(),
            trailing: centres.iter().map(|centre| trailing(centre.y)).collect(),
        }
    }

    fn pressure(&self, at: usize) -> Vec2 {
        self.pressed_by(&self.centre, at)
    }

    fn pressed_by(&self, places: &[Vec2], at: usize) -> Vec2 {
        if at == 0 || at + 1 == places.len() {
            return places[at];
        }
        let bend = places[at - 1] + places[at + 1] - places[at] * 2.0;
        places[at] - bend * self.trailing[at] as f32
    }
}

pub(crate) fn imbalance(body: &Body, worlds: &[Worlds], contacts: &Contacts) -> f32 {
    let weight = Weight::new(body, worlds);
    let misses: Vec<f32> = supports(body, worlds, contacts)
        .iter()
        .enumerate()
        .filter(|(_, support)| !support.is_empty())
        .map(|(at, support)| way_back(support, weight.pressure(at)).length())
        .collect();
    misses.iter().sum::<f32>() / misses.len().max(1) as f32
}

pub(crate) fn balance(score: &mut Score<'_>, contacts: &Contacts, strength: f32) {
    if strength <= 0.0 {
        return;
    }
    leap(score, contacts, strength);
    let body = score.body;
    let worlds = score.worlds();
    let shifts = shifts(body, &worlds, contacts);
    let trunk = trunk_length(body);
    score.each(|at, pose| {
        let shift = shifts[at] * strength;
        lean(body, &worlds[at], pose, shift, trunk);
    });
}

fn trunk_length(body: &Body) -> f32 {
    let rest = body.fk(body.rest_pose());
    let top = rest.position(HumanBone::Neck).y - rest.position(HumanBone::Spine).y;
    top.max(f32::EPSILON) / body.scale()
}

fn lean(body: &Body, worlds: &Worlds, pose: &mut HumanPose, shift: Vec2, trunk: f32) {
    let shift = Vec3::new(shift.x, 0.0, shift.y);
    pose.root_pos += shift;
    let Some(along) = shift.try_normalize() else {
        return;
    };
    let angle = COUNTER_LEAN * shift.length() / trunk;
    let axis = Vec3::Y.cross(-along);
    let by = |share: f32| Quat::from_axis_angle(axis, angle * share);
    turn_in_world(body, worlds, pose, HumanBone::Spine, by(1.0));
    turn_in_world(body, worlds, pose, HumanBone::Head, by(-LEVEL_HEAD));
}

fn shifts(body: &Body, worlds: &[Worlds], contacts: &Contacts) -> Vec<Vec2> {
    let count = worlds.len();
    let weight = Weight::new(body, worlds);
    let supports = supports(body, worlds, contacts);
    let borne: Vec<usize> = (1..count.saturating_sub(1))
        .filter(|at| !supports[*at].is_empty())
        .collect();
    let row = |at: usize| {
        let trailing = weight.trailing[at];
        [
            (at - 1, -CARRIED * trailing),
            (at, CARRIED * (1.0 + 2.0 * trailing)),
            (at + 1, -CARRIED * trailing),
        ]
    };
    let mut band = Band::new(count, 3);
    add_jerk(&mut band, count, SHIFT_STIFFNESS);
    for at in 0..count {
        band.add(at, at, RESERVE);
    }
    for at in &borne {
        let row = row(*at);
        for (one, (frame, factor)) in row.iter().enumerate() {
            for (other, second) in &row[..=one] {
                band.add(*frame, *other, factor * second);
            }
        }
    }
    let mut shifts = vec![Vec2::ZERO; count];
    let Some(factor) = band.factored() else {
        return shifts;
    };
    for _ in 0..ROUNDS {
        let mut right = [vec![0.0f64; count], vec![0.0f64; count]];
        for at in &borne {
            let moved = weight.pressed_by(&shifts, *at) * CARRIED as f32;
            let missing = way_back(&supports[*at], weight.pressure(*at) + moved) + moved;
            for (frame, factor) in row(*at) {
                right[0][frame] += factor * f64::from(missing.x);
                right[1][frame] += factor * f64::from(missing.y);
            }
        }
        let [across, ahead] = right.map(|right| factor.solve(right));
        for (at, shift) in shifts.iter_mut().enumerate() {
            *shift = Vec2::new(across[at] as f32, ahead[at] as f32);
        }
    }
    for shift in &mut shifts {
        let length = shift.length();
        if length > f32::EPSILON {
            *shift *= FARTHEST_SHIFT * (length / FARTHEST_SHIFT).tanh() / length;
        }
    }
    shifts
}

fn leap(score: &mut Score<'_>, contacts: &Contacts, strength: f32) {
    for leap in contacts.ground.leaps() {
        fly(score, leap.start - 1..leap.end + 1, strength);
    }
}

fn fly(score: &mut Score<'_>, frames: Range<usize>, strength: f32) {
    let heights: Vec<f32> = score.poses[frames.clone()]
        .iter()
        .map(|pose| pose.root_pos.y)
        .collect();
    let rises = rises(&heights);
    let leap = rises.iter().copied().fold(0.0, f32::max);
    if leap < LEAST_LEAP {
        return;
    }
    let span = (frames.len() - 1) as f32;
    let seconds = span / FRAMES_PER_SECOND;
    let falls = GRAVITY * seconds * seconds / 8.0;
    let likeness = (leap / falls).min(falls / leap);
    let strength = strength * smoothstep(LIKE_A_FALL, likeness);
    for (step, (at, rise)) in frames.zip(rises).enumerate() {
        let share = step as f32 / span;
        let raise = (4.0 * leap * share * (1.0 - share) - rise) * strength;
        score.poses[at].root_pos.y += raise;
        for foot in &mut score.feet {
            foot.points[at].y += raise;
        }
    }
}
