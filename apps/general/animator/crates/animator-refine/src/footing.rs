use std::ops::{Range, RangeInclusive};

use animator_body::{Body, Joint, Side, Worlds, rotation_vector};
use animator_solve::reach;
use rikka_model_core::glam::{Quat, Vec3};

use crate::contact::{Contacts, Point, Stand};
use crate::joints::{Ranges, face_foot};
use crate::score::Score;
use crate::series::{Spline, Value, envelope, spans};

const HELD: f64 = 2000.0;
const FREE: f64 = 0.02;
const BLEND_STIFFNESS: f64 = 8.0;
const GLIDE_HERTZ: f32 = 1.5;
const PIVOT: f32 = 0.35;
const PIVOT_HERTZ: f32 = 2.5;
const STANDING_HERTZ: f32 = 0.3;
const LONGEST_LEG: f32 = 0.998;
const DEEPEST_DROP: f32 = 0.12;
const DROP_RADIUS: usize = 3;
const LIFT_RADIUS: usize = 1;
const SWING: RangeInclusive<usize> = 4..=24;
const CLEARANCE: f32 = 0.03;
const CLEARANCE_PER_TRAVEL: f32 = 0.15;

pub(crate) fn plant(score: &mut Score<'_>, contacts: &Contacts, strength: f32, joints: f32) {
    if strength > 0.0 {
        for (at, floor) in contacts.ground.floor.iter().enumerate() {
            let drop = floor * strength;
            score.poses[at].root_pos.y -= drop;
            for foot in &mut score.feet {
                foot.points[at].y -= drop;
            }
        }
        let worlds = score.worlds();
        for side in Side::BOTH {
            hold(score, &worlds, contacts, side, strength);
        }
        sink(score, &worlds, contacts, strength);
    }
    let (body, scale) = (score.body, score.body.scale());
    let feet = score.feet.clone();
    let ranges = Ranges::new(body);
    score.each(|at, pose| {
        for (side, foot) in Side::BOTH.into_iter().zip(&feet) {
            let foot = Joint {
                position: foot.points[at] * scale,
                rotation: foot.turns[at],
            };
            reach(
                body,
                pose,
                side.leg(),
                foot.position,
                Some(foot.rotation),
                1.0,
            );
            face_foot(body, &ranges, pose, side.leg(), foot, joints);
        }
    });
}

fn seen_from_ankle(body: &Body, worlds: &[Worlds], side: Side) -> Vec<[Vec3; 2]> {
    let scale = body.scale();
    worlds
        .iter()
        .map(|worlds| {
            let ankle = worlds.joint(side.foot());
            Point::BOTH.map(|point| {
                ankle.rotation.inverse()
                    * (point.place(body, worlds, side) - ankle.position / scale)
            })
        })
        .collect()
}

fn hold(score: &mut Score<'_>, worlds: &[Worlds], contacts: &Contacts, side: Side, strength: f32) {
    let count = score.len();
    let soles = seen_from_ankle(score.body, worlds, side);
    let rest = score.body.fk(score.body.rest_pose()).rotation(side.foot());
    let foot = &mut score.feet[side as usize];

    let mut levelled = vec![None; count];
    for span in flat_spans(contacts, side) {
        let yaws: Vec<Quat> = span
            .clone()
            .map(|at| {
                let [heel, toe] = soles[at];
                let (from, to) = (rest * (toe - heel), foot.turns[at] * (toe - heel));
                Quat::from_rotation_y(to.x.atan2(to.z) - from.x.atan2(from.z))
            })
            .collect();
        for (at, yaw) in span.zip(steadied(&yaws)) {
            levelled[at] = Some(yaw * rest);
        }
    }
    let tilt = blended(&levelled, |at, level: Quat| {
        rotation_vector(level * foot.turns[at].inverse())
    });
    for (turn, tilt) in foot.turns.iter_mut().zip(tilt) {
        *turn = (Quat::from_scaled_axis(tilt * strength) * *turn).normalize();
    }

    let touching =
        |at: usize, point: Point| foot.points[at] + foot.turns[at] * soles[at][point as usize];
    let mut anchors = vec![None; count];
    for point in Point::BOTH {
        for stand in contacts.stands(side, point) {
            let path: Vec<Vec3> = stand
                .frames
                .clone()
                .map(|at| touching(at, point).with_y(0.0))
                .collect();
            for (at, anchor) in stand.frames.clone().zip(anchored(&path, stand)) {
                anchors[at] = Some((point, anchor));
            }
        }
    }
    let shift = blended(&anchors, |at, (point, anchor)| anchor - touching(at, point));
    for (place, shift) in foot.points.iter_mut().zip(shift) {
        *place += shift * strength;
    }

    let lowest = |points: &[Vec3], at: usize| {
        Point::BOTH
            .map(|point| (points[at] + foot.turns[at] * soles[at][point as usize]).y)
            .into_iter()
            .fold(f32::MAX, f32::min)
    };
    for swing in swings(&contacts.planted(side)) {
        let (from, to) = (swing.start - 1, swing.end);
        let travel = (foot.points[to] - foot.points[from]).with_y(0.0).length();
        let highest = swing
            .clone()
            .map(|at| lowest(&foot.points, at))
            .fold(0.0, f32::max);
        let missing = (travel * CLEARANCE_PER_TRAVEL).min(CLEARANCE) - highest;
        if missing > 0.0 {
            for at in swing {
                let share = (at - from) as f32 / (to - from) as f32;
                let bell = (4.0 * share * (1.0 - share)).powi(2);
                foot.points[at].y += missing * bell * strength;
            }
        }
    }
    let sunk: Vec<f32> = (0..count)
        .map(|at| (-lowest(&foot.points, at)).max(0.0))
        .collect();
    for (place, lift) in foot.points.iter_mut().zip(envelope(&sunk, LIFT_RADIUS)) {
        place.y += lift * strength;
    }
}

fn swings(planted: &[bool]) -> Vec<Range<usize>> {
    let mut swings = spans(planted.len(), |at| !planted[at]);
    swings.retain(|swing| {
        swing.start > 0 && swing.end < planted.len() && SWING.contains(&swing.len())
    });
    swings
}

fn flat_spans(contacts: &Contacts, side: Side) -> Vec<Range<usize>> {
    let [heel, toe] = Point::BOTH.map(|point| contacts.touches(side, point));
    spans(heel.len(), |at| heel[at] && toe[at])
}

fn steadied(yaws: &[Quat]) -> Vec<Quat> {
    let turned = |yaw: &Quat| yaws[0].angle_between(*yaw);
    let hertz = match yaws.iter().any(|yaw| turned(yaw) > PIVOT) {
        true => PIVOT_HERTZ,
        false => STANDING_HERTZ,
    };
    Value::smoothed(&Spline::low_pass(yaws.len(), hertz), yaws)
}

fn anchored(path: &[Vec3], stand: &Stand) -> Vec<Vec3> {
    match stand.slides {
        true => Value::smoothed(&Spline::low_pass(path.len(), GLIDE_HERTZ), path),
        false => vec![path.iter().sum::<Vec3>() / path.len() as f32; path.len()],
    }
}

fn blended<T: Copy>(targets: &[Option<T>], offset: impl Fn(usize, T) -> Vec3) -> Vec<Vec3> {
    let weights = targets
        .iter()
        .map(|target| match target {
            Some(_) => HELD,
            None => FREE,
        })
        .collect();
    let offsets: Vec<Vec3> = targets
        .iter()
        .enumerate()
        .map(|(at, target)| target.map_or(Vec3::ZERO, |target| offset(at, target)))
        .collect();
    Value::smoothed(&Spline::new(weights, BLEND_STIFFNESS), &offsets)
}

fn sink(score: &mut Score<'_>, worlds: &[Worlds], contacts: &Contacts, strength: f32) {
    let body = score.body;
    let scale = body.scale();
    let mut drops = vec![0.0f32; score.len()];
    for side in Side::BOTH {
        let [upper, lower, foot] = side.leg().chain();
        let length = (body.offset(lower).length() + body.offset(foot).length()) / scale;
        let planted = contacts.planted(side);
        for (at, drop) in drops.iter_mut().enumerate().filter(|(at, _)| planted[*at]) {
            let hip = worlds[at].position(upper) / scale;
            let ankle = score.feet[side as usize].points[at];
            let across = (hip - ankle).with_y(0.0).length();
            let tallest = ((length * LONGEST_LEG).powi(2) - across * across)
                .max(0.0)
                .sqrt();
            *drop = drop.max(hip.y - ankle.y - tallest);
        }
    }
    for drop in &mut drops {
        *drop = drop.clamp(0.0, DEEPEST_DROP);
    }
    for (pose, drop) in score.poses.iter_mut().zip(envelope(&drops, DROP_RADIUS)) {
        pose.root_pos.y -= drop * strength;
    }
}
