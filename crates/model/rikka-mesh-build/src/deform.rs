use glam::{Mat3, Quat, Vec3};
use rikka_polymesh::Polymesh;
use rikka_sparse::{Limits, Triplets};

use crate::PARALLEL;
use crate::error::{Error, Result};

const ROUNDS: usize = 12;
const ROTATION_STEPS: usize = 12;

/// How influence fades from the middle of a brush to its edge.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Falloff {
    #[default]
    Smooth,
    Linear,
    Sharp,
    /// Fades like a ball, full for longest.
    Round,
}

impl Falloff {
    /// The influence at a distance, given as a share of the radius.
    #[must_use]
    pub fn at(self, share: f32) -> f32 {
        let left = (1.0 - share).clamp(0.0, 1.0);
        match self {
            Falloff::Smooth => left * left * (3.0 - 2.0 * left),
            Falloff::Linear => left,
            Falloff::Sharp => left * left,
            Falloff::Round => (left * (2.0 - left)).sqrt(),
        }
    }
}

/// Full weight on the marked points, fading over `radius` along the edges of the mesh.
#[must_use]
pub fn falloff_weights(
    mesh: &Polymesh,
    marked: &[bool],
    radius: f32,
    falloff: Falloff,
) -> Vec<f32> {
    let mut distances: Vec<f32> = marked
        .iter()
        .map(|&marked| if marked { 0.0 } else { f32::INFINITY })
        .collect();
    if radius > 0.0 {
        let point_edges = mesh.point_edges();
        let mut waiting: std::collections::BinaryHeap<Reached> = marked
            .iter()
            .enumerate()
            .filter(|(_, marked)| **marked)
            .map(|(point, _)| Reached(0.0, point as u32))
            .collect();
        while let Some(Reached(distance, point)) = waiting.pop() {
            if distance > distances[point as usize] {
                continue;
            }
            for &edge in point_edges.get(point as usize) {
                let [a, b] = mesh.edges[edge as usize];
                let other = if a == point { b } else { a };
                let length = mesh.positions[a as usize].distance(mesh.positions[b as usize]);
                let reached = distance + length;
                if reached < distances[other as usize] && reached <= radius {
                    distances[other as usize] = reached;
                    waiting.push(Reached(reached, other));
                }
            }
        }
    }
    distances
        .into_iter()
        .map(|distance| match distance {
            0.0 => 1.0,
            _ if distance.is_finite() => falloff.at(distance / radius),
            _ => 0.0,
        })
        .collect()
}

struct Reached(f32, u32);

impl PartialEq for Reached {
    fn eq(&self, other: &Reached) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for Reached {}

impl PartialOrd for Reached {
    fn partial_cmp(&self, other: &Reached) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Reached {
    fn cmp(&self, other: &Reached) -> std::cmp::Ordering {
        other.0.total_cmp(&self.0).then(other.1.cmp(&self.1))
    }
}

/// A point that has to end up somewhere, and how strongly.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pin {
    pub point: u32,
    pub target: Vec3,
    pub strength: f32,
}

/// Bends the mesh so that pinned points reach their targets while every neighbourhood keeps its
/// shape as well as it can. Pieces without a pin stay where they are.
pub fn deform_rigidly(mesh: &mut Polymesh, pins: &[Pin]) -> Result<()> {
    if pins.is_empty() {
        return Err(Error::NoPins);
    }
    let rest = mesh.positions.clone();
    let count = rest.len();
    let mut neighbours: Vec<Vec<(u32, f32)>> = vec![Vec::new(); count];
    for &[a, b] in &mesh.edges {
        let weight = 1.0 / rest[a as usize].distance(rest[b as usize]).max(1e-6);
        neighbours[a as usize].push((b, weight));
        neighbours[b as usize].push((a, weight));
    }
    let mean = neighbours
        .iter()
        .map(|around| around.iter().map(|(_, weight)| weight).sum::<f32>())
        .sum::<f32>()
        / count.max(1) as f32;
    let reached = reached_by(pins, &neighbours);
    let mut triplets = Triplets::new(count);
    for (point, around) in neighbours.iter().enumerate() {
        if !reached[point] {
            triplets.add(point, point, 1.0);
            continue;
        }
        for &(other, weight) in around {
            triplets.add(point, point, f64::from(weight));
            triplets.add(point, other as usize, -f64::from(weight));
        }
    }
    let force = |pin: &Pin| f64::from(pin.strength.clamp(0.0, 1.0) * mean * 100.0);
    for pin in pins {
        triplets.add(pin.point as usize, pin.point as usize, force(pin));
    }
    let matrix = triplets.build();
    let mut placed = rest.clone();
    let mut turns = vec![Quat::IDENTITY; count];
    for _ in 0..ROUNDS {
        let mut right = vec![[0.0f64; 3]; count];
        for (point, around) in neighbours.iter().enumerate() {
            if !reached[point] {
                right[point] = rest[point].as_dvec3().to_array();
                continue;
            }
            let own = turns[point];
            let mut sum = Vec3::ZERO;
            for &(other, weight) in around {
                let edge = rest[point] - rest[other as usize];
                sum += (own * edge + turns[other as usize] * edge) * 0.5 * weight;
            }
            right[point] = sum.as_dvec3().to_array();
        }
        for pin in pins {
            let force = force(pin);
            let target = pin.target.as_dvec3().to_array();
            for axis in 0..3 {
                right[pin.point as usize][axis] += target[axis] * force;
            }
        }
        let solutions = PARALLEL.map(&[0, 1, 2], |&axis: &usize| {
            let side: Vec<f64> = right.iter().map(|value| value[axis]).collect();
            let mut solved: Vec<f64> = placed.iter().map(|at| f64::from(at[axis])).collect();
            matrix.solve(&side, &mut solved, Limits::default());
            solved
        });
        for (axis, solved) in solutions.into_iter().enumerate() {
            if solved.iter().any(|value| !value.is_finite()) {
                return Err(Error::Unsettled);
            }
            for (at, value) in placed.iter_mut().zip(solved) {
                at[axis] = value as f32;
            }
        }
        for (point, around) in neighbours.iter().enumerate() {
            let mut covariance = Mat3::ZERO;
            for &(other, weight) in around {
                let before = rest[point] - rest[other as usize];
                let after = placed[point] - placed[other as usize];
                covariance += Mat3::from_cols(
                    after * before.x * weight,
                    after * before.y * weight,
                    after * before.z * weight,
                );
            }
            turns[point] = nearest_turn(covariance, turns[point]);
        }
    }
    for key in &mut mesh.shape_keys.keys {
        for (point, position) in key.positions.iter_mut().enumerate() {
            *position = placed[point] + turns[point] * (*position - rest[point]);
        }
    }
    mesh.positions = placed;
    Ok(())
}

fn reached_by(pins: &[Pin], neighbours: &[Vec<(u32, f32)>]) -> Vec<bool> {
    let mut reached = vec![false; neighbours.len()];
    let mut waiting: Vec<u32> = pins.iter().map(|pin| pin.point).collect();
    while let Some(point) = waiting.pop() {
        if !std::mem::replace(&mut reached[point as usize], true) {
            waiting.extend(neighbours[point as usize].iter().map(|(other, _)| *other));
        }
    }
    reached
}

fn nearest_turn(covariance: Mat3, start: Quat) -> Quat {
    let mut turn = start;
    for _ in 0..ROTATION_STEPS {
        let axes = Mat3::from_quat(turn);
        let pull = axes.x_axis.cross(covariance.x_axis)
            + axes.y_axis.cross(covariance.y_axis)
            + axes.z_axis.cross(covariance.z_axis);
        let hold = axes.x_axis.dot(covariance.x_axis)
            + axes.y_axis.dot(covariance.y_axis)
            + axes.z_axis.dot(covariance.z_axis);
        let step = pull / (hold.abs() + 1e-9);
        let angle = step.length();
        if angle < 1e-6 {
            break;
        }
        turn = (Quat::from_axis_angle(step / angle, angle) * turn).normalize();
    }
    turn
}
