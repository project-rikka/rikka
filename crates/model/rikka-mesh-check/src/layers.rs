use glam::Vec3;
use rikka_polymesh::GroupedIndices;

use crate::PARALLEL;
use crate::shell::{Shell, Touch};

const SPREAD_ROUNDS: usize = 3;
const BESIDE: f32 = 0.002;
const SQUARE: f32 = 0.8;
const LEAST: f32 = 1e-5;
const CLOSER: f32 = 0.5;
const FARTHEST: f32 = 0.5;
const THINNEST: f32 = 0.001;
const THICKEST: f32 = 0.01;

/// A point of the outer layer that lies too deep.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sunken {
    pub point: u32,
    /// How far it is from where it belongs.
    pub depth: f32,
    pub out: Vec3,
}

/// A point of the inner layer that sticks out through a face of the outer one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Poke {
    pub point: u32,
    pub depth: f32,
    pub out: Vec3,
    pub triangle: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Contact {
    pub sunken: Vec<Sunken>,
    pub pokes: Vec<Poke>,
}

impl Contact {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.sunken.is_empty() && self.pokes.is_empty()
    }

    /// The deepest spot.
    #[must_use]
    pub fn depth(&self) -> f32 {
        let sunken = self.sunken.iter().map(|sunken| sunken.depth);
        let pokes = self.pokes.iter().map(|poke| poke.depth);
        sunken.chain(pokes).fold(0.0, f32::max)
    }
}

/// Whether a point below a surface lies under it, and not beside where an open surface ends.
fn is_under(point: Vec3, touch: &Touch) -> bool {
    let away = point - touch.at;
    touch.height > -BESIDE || away.dot(touch.normal) < -away.length() * SQUARE
}

/// Which points of an outer layer lie where a pose presses the inner layer onto itself, such as
/// under an arm. No outer layer fits in between there. Both shells list the same triangles, at
/// rest and in the pose; `outer` is the outer layer at rest.
#[must_use]
pub fn pressed(rest: &Shell, posed: &Shell, outer: &[Vec3]) -> Vec<bool> {
    PARALLEL.map(outer, |&position| {
        let Some(own) = rest.touch(position, FARTHEST) else {
            return false;
        };
        let corners = posed.triangles()[own.triangle as usize];
        let (mut at, mut normal) = (Vec3::ZERO, Vec3::ZERO);
        for (corner, weight) in corners.into_iter().zip(own.weights.to_array()) {
            at += posed.positions()[corner as usize] * weight;
            normal += posed.normal(corner as usize) * weight;
        }
        let height = own.height.clamp(THINNEST, THICKEST);
        let place = at + normal.normalize_or_zero() * height;
        posed
            .touch(place, FARTHEST)
            .is_some_and(|touch| touch.height < height * CLOSER)
    })
}

/// Finds where the outer layer is closer than `clearance` above the inner one. `reach` is how
/// far away a surface still counts as the one below. `outer_counts` and `inner_counts` leave
/// points out.
#[must_use]
pub fn sunken(
    inner: &Shell,
    outer: &Shell,
    clearance: f32,
    reach: f32,
    outer_counts: &(dyn Fn(u32) -> bool + Sync),
    inner_counts: &(dyn Fn(u32) -> bool + Sync),
) -> Contact {
    let sunken = |index: usize| {
        let point = index as u32;
        let position = outer.positions()[index];
        let touch = outer_counts(point)
            .then(|| inner.touch(position, reach))
            .flatten()?;
        (touch.height < clearance && !touch.on_rim && is_under(position, &touch)).then_some(
            Sunken {
                point,
                depth: clearance - touch.height,
                out: touch.normal,
            },
        )
    };
    let poke = |index: usize| {
        let point = index as u32;
        let touch = inner_counts(point)
            .then(|| outer.touch(inner.positions()[index], reach))
            .flatten()?;
        let corners = outer.triangles()[touch.triangle as usize];
        let counted = corners.iter().filter(|&&corner| outer_counts(corner));
        let is_above =
            touch.height > LEAST && !touch.on_rim && inner.normal(index).dot(touch.normal) > 0.3;
        if !is_above || counted.count() < 2 {
            return None;
        }
        let below = inner.touch(touch.at, reach)?;
        let depth = touch.height.min(-below.height);
        (is_under(touch.at, &below) && depth > LEAST).then_some(Poke {
            point,
            depth: depth + clearance,
            out: touch.normal,
            triangle: touch.triangle,
        })
    };
    Contact {
        sunken: PARALLEL.concat_chunks(outer.positions().len(), |range| {
            range.filter_map(sunken).collect()
        }),
        pokes: PARALLEL.concat_chunks(inner.positions().len(), |range| {
            range.filter_map(poke).collect()
        }),
    }
}

/// How far every point of the outer layer moves to leave the contact, spread to the points
/// around so that no step shows. `neighbours` lists the points each one is joined to, and
/// `holds` says how freely a point moves, from 0 to 1.
#[must_use]
pub fn lifted(
    outer: &Shell,
    contact: &Contact,
    neighbours: &GroupedIndices,
    holds: &dyn Fn(u32) -> f32,
) -> Vec<Vec3> {
    let mut moves = vec![Vec3::ZERO; outer.positions().len()];
    let mut raise = |point: u32, wanted: Vec3| {
        let known = &mut moves[point as usize];
        let direction = wanted.normalize_or_zero();
        let missing = wanted.length() - known.dot(direction);
        if missing > 0.0 {
            *known += direction * missing;
        }
    };
    for sunken in &contact.sunken {
        raise(sunken.point, sunken.out * sunken.depth);
    }
    for poke in &contact.pokes {
        for corner in outer.triangles()[poke.triangle as usize] {
            raise(corner, poke.out * poke.depth);
        }
    }
    for _ in 0..SPREAD_ROUNDS {
        let before = moves.clone();
        for (point, around) in neighbours.iter().enumerate() {
            if around.is_empty() {
                continue;
            }
            let mean = around
                .iter()
                .map(|&other| before[other as usize])
                .sum::<Vec3>()
                / around.len() as f32;
            if mean.length_squared() > before[point].length_squared() {
                moves[point] = before[point].lerp(mean, 0.7);
            }
        }
    }
    for (point, step) in moves.iter_mut().enumerate() {
        *step *= holds(point as u32).clamp(0.0, 1.0);
    }
    moves
}
