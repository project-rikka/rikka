use glam::{DVec2, Vec2, Vec3};
use rikka_polymesh::Polymesh;
use rikka_sparse::{Limits, Matrix, Triplets};
use rustc_hash::FxHashMap;

use crate::charts::Chart;

const RIGID_ROUNDS: usize = 24;
const LEAST_COTANGENT: f64 = 0.02;
const MOST_COTANGENT: f64 = 50.0;

/// Why a chart cannot lie flat.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Unflattenable {
    #[error("it is closed all around and needs a seam")]
    Closed,

    #[error("it has no area")]
    NoArea,
}

/// Corners of a map that keep their place.
#[derive(Clone, Copy, Debug)]
pub struct Pins<'a> {
    /// Whether each corner is held.
    pub held: &'a [bool],
    /// Where each corner is.
    pub uvs: &'a [Vec2],
}

impl Pins<'_> {
    /// The held places of a chart.
    #[must_use]
    pub fn of(&self, chart: &Chart) -> Vec<(usize, Vec2)> {
        let places = chart.places.iter().enumerate();
        places
            .filter_map(|(place, corners)| {
                let mut corners = corners.iter().map(|&corner| corner as usize);
                let corner = corners.find(|&corner| self.held[corner])?;
                Some((place, self.uvs[corner]))
            })
            .collect()
    }

    /// Whether held places lie apart, so that they tell how large the chart is.
    pub(crate) fn give_size(held: &[(usize, Vec2)]) -> bool {
        held.iter().any(|(_, at)| at.distance(held[0].1) > 1e-6)
    }
}

struct Triangle {
    places: [usize; 3],
    flat: [DVec2; 3],
    cotangents: [f64; 3],
    area: f64,
}

/// Spreads a chart in the plane. Answers one point for each of its places. Two or more pinned
/// places stay where they are and give the size; otherwise the chart has its true size.
pub fn flatten(
    mesh: &Polymesh,
    chart: &Chart,
    pins: Option<Pins<'_>>,
) -> Result<Vec<Vec2>, Unflattenable> {
    let mut triangles = triangles(mesh, chart);
    if triangles.is_empty() {
        return Err(Unflattenable::NoArea);
    }
    let count = chart.places.len();
    if !has_rim(&triangles) {
        return Err(Unflattenable::Closed);
    }
    let held = pins.map(|pins| pins.of(chart)).unwrap_or_default();
    let is_held = Pins::give_size(&held);
    let held: Vec<(usize, DVec2)> = held
        .into_iter()
        .map(|(place, at)| (place, at.as_dvec2()))
        .collect();
    let mut placed = match is_held {
        true => conformal(&triangles, count, &held),
        false => conformal(&triangles, count, &far_apart(mesh, chart, &triangles)),
    };
    let area: f64 = triangles.iter().map(|triangle| triangle.area).sum();
    let mapped = mapped_area(&triangles, &placed);
    if !mapped.is_finite() || mapped.abs() < 1e-20 {
        return Err(Unflattenable::NoArea);
    }
    let scale = (area / mapped.abs()).sqrt();
    if is_held {
        resize(&mut triangles, DVec2::splat(1.0 / scale));
        let fixed = marked(count, held.iter().map(|(place, _)| *place));
        let rigid = rigid(&triangles, &placed, &fixed, RIGID_ROUNDS);
        return Ok(better(&triangles, rigid, placed));
    }
    for place in &mut placed {
        *place *= scale;
        if mapped < 0.0 {
            place.x = -place.x;
        }
    }
    let rigid = rigid(&triangles, &placed, &vec![false; count], RIGID_ROUNDS);
    Ok(better(&triangles, rigid, placed))
}

/// Evens the stretch of a chart out from where it lies, at the size it has. Held places stay.
/// More rounds go further.
pub fn relax(
    mesh: &Polymesh,
    chart: &Chart,
    pins: Pins<'_>,
    rounds: usize,
) -> Result<Vec<Vec2>, Unflattenable> {
    let mut triangles = triangles(mesh, chart);
    let placed = chart.read(pins.uvs).into_iter();
    let placed: Vec<DVec2> = placed.map(|at| at.as_dvec2()).collect();
    let area: f64 = triangles.iter().map(|triangle| triangle.area).sum();
    let mapped = mapped_area(&triangles, &placed);
    if !mapped.is_finite() || mapped.abs() < 1e-20 || area < 1e-20 {
        return Err(Unflattenable::NoArea);
    }
    let scale = (mapped.abs() / area).sqrt();
    resize(&mut triangles, DVec2::new(scale * mapped.signum(), scale));
    let fixed = marked(
        placed.len(),
        pins.of(chart).into_iter().map(|(place, _)| place),
    );
    let mut relaxed = rigid(&triangles, &placed, &fixed, rounds);
    if !fixed.contains(&true) {
        let middle = |places: &[DVec2]| places.iter().sum::<DVec2>() / places.len() as f64;
        let back = middle(&placed) - middle(&relaxed);
        relaxed.iter_mut().for_each(|place| *place += back);
    }
    Ok(relaxed.iter().map(|place| place.as_vec2()).collect())
}

fn marked(count: usize, places: impl Iterator<Item = usize>) -> Vec<bool> {
    let mut mask = vec![false; count];
    for place in places {
        mask[place] = true;
    }
    mask
}

fn resize(triangles: &mut [Triangle], scale: DVec2) {
    for triangle in triangles {
        triangle.flat = triangle.flat.map(|corner| corner * scale);
    }
}

fn mapped_area(triangles: &[Triangle], placed: &[DVec2]) -> f64 {
    let area = |triangle: &Triangle| {
        let [a, b, c] = triangle.places.map(|place| placed[place]);
        (b - a).perp_dot(c - a) * 0.5
    };
    triangles.iter().map(area).sum()
}

fn better(triangles: &[Triangle], rigid: Vec<DVec2>, conformal: Vec<DVec2>) -> Vec<Vec2> {
    let result = match turned_over(triangles, &rigid) <= turned_over(triangles, &conformal) {
        true => rigid,
        false => conformal,
    };
    result.iter().map(|place| place.as_vec2()).collect()
}

fn triangles(mesh: &Polymesh, chart: &Chart) -> Vec<Triangle> {
    let place_of = chart.place_of();
    let mut found = Vec::new();
    for &face in &chart.faces {
        let corners: Vec<usize> = mesh.face(face as usize).collect();
        for fan in face_triangles(mesh, &corners) {
            let points = fan.map(|corner| mesh.positions[mesh.corner_verts[corner] as usize]);
            let places = fan.map(|corner| place_of[&(corner as u32)]);
            if places[0] == places[1] || places[1] == places[2] || places[2] == places[0] {
                continue;
            }
            if let Some(triangle) = laid_out(points, places) {
                found.push(triangle);
            }
        }
    }
    found
}

fn face_triangles(mesh: &Polymesh, corners: &[usize]) -> Vec<[usize; 3]> {
    let at = |index: usize| mesh.positions[mesh.corner_verts[corners[index]] as usize];
    if corners.len() == 4 && at(0).distance_squared(at(2)) > at(1).distance_squared(at(3)) {
        return vec![
            [corners[1], corners[2], corners[3]],
            [corners[1], corners[3], corners[0]],
        ];
    }
    (1..corners.len() - 1)
        .map(|index| [corners[0], corners[index], corners[index + 1]])
        .collect()
}

fn laid_out(points: [Vec3; 3], places: [usize; 3]) -> Option<Triangle> {
    let [a, b, c] = points.map(Vec3::as_dvec3);
    let (first, second) = (b - a, c - a);
    let length = first.length();
    let cross = first.cross(second);
    let area = cross.length() * 0.5;
    if length < 1e-12 || area < 1e-16 {
        return None;
    }
    let along = first / length;
    let flat = [
        DVec2::ZERO,
        DVec2::new(length, 0.0),
        DVec2::new(second.dot(along), area * 2.0 / length),
    ];
    let cotangent = |at: usize| {
        let (here, next, last) = (flat[at], flat[(at + 1) % 3], flat[(at + 2) % 3]);
        let (u, v) = (next - here, last - here);
        (u.dot(v) / u.perp_dot(v).abs().max(1e-30)).clamp(LEAST_COTANGENT, MOST_COTANGENT)
    };
    Some(Triangle {
        places,
        flat,
        cotangents: [cotangent(0), cotangent(1), cotangent(2)],
        area,
    })
}

fn has_rim(triangles: &[Triangle]) -> bool {
    let mut edges: FxHashMap<[usize; 2], u32> = FxHashMap::default();
    for triangle in triangles {
        for at in 0..3 {
            let mut edge = [triangle.places[at], triangle.places[(at + 1) % 3]];
            edge.sort_unstable();
            *edges.entry(edge).or_default() += 1;
        }
    }
    edges.values().any(|users| *users == 1)
}

/// Two places far from each other, held at their distance.
fn far_apart(mesh: &Polymesh, chart: &Chart, triangles: &[Triangle]) -> [(usize, DVec2); 2] {
    let position =
        |place: usize| mesh.positions[mesh.corner_verts[chart.places[place][0] as usize] as usize];
    let farthest = |from: usize| {
        triangles
            .iter()
            .flat_map(|triangle| triangle.places)
            .max_by(|&a, &b| {
                let distance = |place: usize| position(place).distance_squared(position(from));
                distance(a).total_cmp(&distance(b)).then(b.cmp(&a))
            })
            .unwrap_or(from)
    };
    let first = farthest(triangles[0].places[0]);
    let second = farthest(first);
    let [first, second] = match first == second {
        true => [triangles[0].places[0], triangles[0].places[1]],
        false => [first, second],
    };
    let span = f64::from(position(first).distance(position(second))).max(1e-6);
    [(first, DVec2::ZERO), (second, DVec2::new(span, 0.0))]
}

fn conformal(triangles: &[Triangle], count: usize, pins: &[(usize, DVec2)]) -> Vec<DVec2> {
    let mut pinned: Vec<Option<DVec2>> = vec![None; count];
    for &(place, at) in pins {
        pinned[place] = Some(at);
    }
    let mut free = vec![usize::MAX; count];
    let mut used = 0;
    for triangle in triangles {
        for place in triangle.places {
            if free[place] == usize::MAX && pinned[place].is_none() {
                free[place] = used;
                used += 1;
            }
        }
    }
    let mut triplets = Triplets::new(used * 2);
    let mut right = vec![0.0; used * 2];
    for triangle in triangles {
        let weight = 1.0 / (2.0 * triangle.area).sqrt();
        let coefficients = [0, 1, 2]
            .map(|at| (triangle.flat[(at + 2) % 3] - triangle.flat[(at + 1) % 3]) * weight);
        let mut rows: [Vec<(usize, f64)>; 2] = [Vec::new(), Vec::new()];
        let mut constant = [0.0; 2];
        for at in 0..3 {
            let place = triangle.places[at];
            let factor = coefficients[at];
            match pinned[place] {
                Some(known) => {
                    constant[0] -= factor.x * known.x - factor.y * known.y;
                    constant[1] -= factor.y * known.x + factor.x * known.y;
                }
                None => {
                    let (u, v) = (free[place] * 2, free[place] * 2 + 1);
                    rows[0].extend([(u, factor.x), (v, -factor.y)]);
                    rows[1].extend([(u, factor.y), (v, factor.x)]);
                }
            }
        }
        for (row, constant) in rows.iter().zip(constant) {
            for &(column, value) in row {
                right[column] += value * constant;
                for &(other, factor) in row {
                    triplets.add(column, other, value * factor);
                }
            }
        }
    }
    let mut solution = vec![0.0; used * 2];
    triplets.build().solve(
        &right,
        &mut solution,
        Limits {
            tolerance: 1e-8,
            iterations: 20_000,
        },
    );
    (0..count)
        .map(|place| match pinned[place] {
            Some(known) => known,
            None if free[place] == usize::MAX => DVec2::ZERO,
            None => DVec2::new(solution[free[place] * 2], solution[free[place] * 2 + 1]),
        })
        .collect()
}

const ANCHOR: f64 = 1e-9;

/// The equations of the free places, whose numbers `free` has.
fn stiffness(triangles: &[Triangle], free: &[Option<usize>], used: usize) -> Matrix {
    let mut triplets = Triplets::new(used);
    for place in 0..used {
        triplets.add(place, place, ANCHOR);
    }
    for triangle in triangles {
        for at in 0..3 {
            let ends = [(at + 1) % 3, (at + 2) % 3].map(|end| free[triangle.places[end]]);
            let weight = triangle.cotangents[at];
            for end in ends.into_iter().flatten() {
                triplets.add(end, end, weight);
            }
            if let [Some(a), Some(b)] = ends {
                triplets.add(a, b, -weight);
                triplets.add(b, a, -weight);
            }
        }
    }
    triplets.build()
}

fn rigid(triangles: &[Triangle], start: &[DVec2], fixed: &[bool], rounds: usize) -> Vec<DVec2> {
    let mut used = 0;
    let free: Vec<Option<usize>> = fixed
        .iter()
        .map(|&fixed| {
            (!fixed).then(|| {
                used += 1;
                used - 1
            })
        })
        .collect();
    let mut placed = start.to_vec();
    if used == 0 {
        return placed;
    }
    let matrix = stiffness(triangles, &free, used);
    for _ in 0..rounds {
        let mut right = vec![DVec2::ZERO; used];
        for (free, place) in free.iter().zip(&placed) {
            if let Some(free) = free {
                right[*free] = *place * ANCHOR;
            }
        }
        for triangle in triangles {
            let now = triangle.places.map(|place| placed[place]);
            let (mut cos, mut sin) = (0.0, 0.0);
            for at in 0..3 {
                let (from, to) = ((at + 1) % 3, (at + 2) % 3);
                let rest = triangle.flat[to] - triangle.flat[from];
                let moved = now[to] - now[from];
                cos += triangle.cotangents[at] * rest.dot(moved);
                sin += triangle.cotangents[at] * rest.perp_dot(moved);
            }
            let length = cos.hypot(sin).max(1e-30);
            let turn = DVec2::new(cos / length, sin / length);
            for at in 0..3 {
                let (from, to) = ((at + 1) % 3, (at + 2) % 3);
                let edge = turn.rotate(triangle.flat[to] - triangle.flat[from]);
                let weight = triangle.cotangents[at];
                for (end, other, pull) in [(to, from, edge), (from, to, -edge)] {
                    let (end, other) = (triangle.places[end], triangle.places[other]);
                    let Some(end) = free[end] else {
                        continue;
                    };
                    right[end] += pull * weight;
                    if free[other].is_none() {
                        right[end] += placed[other] * weight;
                    }
                }
            }
        }
        for axis in 0..2 {
            let side: Vec<f64> = right.iter().map(|value| value[axis]).collect();
            let moving = || (0..placed.len()).filter(|&place| free[place].is_some());
            let mut solved: Vec<f64> = moving().map(|place| placed[place][axis]).collect();
            matrix.solve(
                &side,
                &mut solved,
                Limits {
                    tolerance: 1e-6,
                    iterations: 2000,
                },
            );
            let moving: Vec<usize> = moving().collect();
            for (place, value) in moving.into_iter().zip(solved) {
                placed[place][axis] = value;
            }
        }
    }
    placed
}

fn turned_over(triangles: &[Triangle], placed: &[DVec2]) -> usize {
    triangles
        .iter()
        .filter(|triangle| {
            let [a, b, c] = triangle.places.map(|place| placed[place]);
            let area = (b - a).perp_dot(c - a);
            !area.is_finite() || area <= 0.0
        })
        .count()
}
