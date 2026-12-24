use std::cmp::Ordering;
use std::collections::BinaryHeap;

use glam::{Vec2, Vec3};
use rikka_mesh_build::rims_of;
use rikka_polymesh::{GroupedIndices, Polymesh};
use rustc_hash::FxHashMap;

use crate::PARALLEL;
use crate::charts::{Chart, charts};
use crate::flatten::{Pins, flatten};
use crate::quality::Quality;

/// How far, in degrees, faces usually turn away from each other before a seam goes between them.
pub const FOLD: f32 = 75.0;

const MOST_STRETCH: f32 = 1.5;
const DEEPEST: u32 = 5;
const FRONT_COST: f32 = 3.0;
const HALVING_ROUNDS: usize = 12;

#[derive(Clone, Copy, PartialEq)]
struct Visit {
    cost: f32,
    point: u32,
}

impl Eq for Visit {}

impl Ord for Visit {
    fn cmp(&self, other: &Visit) -> Ordering {
        other
            .cost
            .total_cmp(&self.cost)
            .then(other.point.cmp(&self.point))
    }
}

impl PartialOrd for Visit {
    fn partial_cmp(&self, other: &Visit) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

struct Ground<'a> {
    mesh: &'a Polymesh,
    normals: Vec<Vec3>,
    around: GroupedIndices,
    edge_faces: GroupedIndices,
}

impl Ground<'_> {
    fn new(mesh: &Polymesh) -> Ground<'_> {
        Ground {
            mesh,
            normals: mesh.point_normals(),
            around: mesh.point_edges(),
            edge_faces: mesh.edge_faces(),
        }
    }
}

/// The cheapest edges from one set of points to another. Seams over the front cost more.
fn route(
    ground: &Ground<'_>,
    from: &[u32],
    is_end: &dyn Fn(u32) -> bool,
    is_open: &dyn Fn(usize) -> bool,
) -> Option<Vec<u32>> {
    let Ground {
        mesh,
        normals,
        around,
        ..
    } = ground;
    let mut costs = vec![f32::INFINITY; mesh.point_count()];
    let mut back: Vec<Option<(u32, u32)>> = vec![None; mesh.point_count()];
    let mut waiting = BinaryHeap::new();
    for &point in from {
        costs[point as usize] = 0.0;
        waiting.push(Visit { cost: 0.0, point });
    }
    while let Some(Visit { cost, point }) = waiting.pop() {
        if cost > costs[point as usize] {
            continue;
        }
        if is_end(point) {
            let mut edges = Vec::new();
            let mut at = point;
            while let Some((edge, before)) = back[at as usize] {
                edges.push(edge);
                at = before;
            }
            return Some(edges);
        }
        for &edge in around.get(point as usize) {
            if !is_open(edge as usize) {
                continue;
            }
            let [a, b] = mesh.edges[edge as usize];
            let next = if a == point { b } else { a };
            let length = mesh.positions[a as usize].distance(mesh.positions[b as usize]);
            let front = (normals[a as usize].z + normals[b as usize].z).max(0.0) * 0.5;
            let cost = cost + length * (1.0 + front * FRONT_COST);
            if cost < costs[next as usize] {
                costs[next as usize] = cost;
                back[next as usize] = Some((edge, point));
                waiting.push(Visit { cost, point: next });
            }
        }
    }
    None
}

/// The edges of a short way through all the points in order that keeps off the front, or none
/// when it would leap between separate pieces.
#[must_use]
pub fn seam_through(mesh: &Polymesh, points: &[u32]) -> Option<Vec<u32>> {
    let ground = Ground::new(mesh);
    let mut edges = Vec::new();
    for pair in points.windows(2) {
        let end = pair[1];
        edges.extend(route(&ground, &pair[..1], &|point| point == end, &|_| {
            true
        })?);
    }
    Some(edges)
}

/// Cuts every edge whose two faces belong apart.
pub fn cut_between(
    mesh: &Polymesh,
    cuts: &mut [bool],
    belong_apart: impl Fn(usize, usize) -> bool,
) {
    let around = mesh.edge_faces();
    for (edge, cut) in cuts.iter_mut().enumerate() {
        if let [a, b] = around.get(edge) {
            *cut |= belong_apart(*a as usize, *b as usize);
        }
    }
}

/// Cuts where the material changes, and where the surface folds by more than `angle` degrees.
/// Only edges between faces that are `inside` are cut.
pub fn cut_folds(
    mesh: &Polymesh,
    cuts: &mut [bool],
    angle: Option<f32>,
    inside: impl Fn(usize) -> bool,
) {
    let normals = mesh.face_normals();
    let least = angle.map(|angle| angle.to_radians().cos());
    cut_between(mesh, cuts, |a, b| {
        let folds = least.is_some_and(|least| normals[a].dot(normals[b]) < least);
        inside(a) && inside(b) && (folds || mesh.material_index(a) != mesh.material_index(b))
    });
}

fn mask_of(mesh: &Polymesh, faces: &[u32]) -> Vec<bool> {
    let mut mask = vec![false; mesh.face_count()];
    for &face in faces {
        mask[face as usize] = true;
    }
    mask
}

/// Slits a tube open, or a closed piece from end to end.
fn slit(ground: &Ground<'_>, faces: &[u32], cuts: &mut [bool]) -> bool {
    let mesh = ground.mesh;
    let mask = mask_of(mesh, faces);
    let mut inside = vec![false; mesh.edge_count()];
    for &face in faces {
        for corner in mesh.face(face as usize) {
            inside[mesh.corner_edges[corner] as usize] = true;
        }
    }
    let is_open = |edge: usize| inside[edge];
    let rims = rims_of(mesh, &mask);
    let mut changed = false;
    if rims.len() > 1 {
        let mut rim_of: FxHashMap<u32, usize> = FxHashMap::default();
        for (rim, chain) in rims.iter().enumerate().skip(1) {
            rim_of.extend(chain.points.iter().map(|&point| (point, rim)));
        }
        let mut joined: Vec<u32> = rims[0].points.clone();
        while !rim_of.is_empty() {
            let is_end = |point: u32| rim_of.contains_key(&point);
            let Some(edges) = route(ground, &joined, &is_end, &is_open) else {
                break;
            };
            let mut reached: Vec<usize> = Vec::new();
            for edge in edges {
                changed |= !std::mem::replace(&mut cuts[edge as usize], true);
                let points = mesh.edges[edge as usize];
                reached.extend(points.iter().filter_map(|point| rim_of.get(point)));
                joined.extend(points);
            }
            if reached.is_empty() {
                reached.extend(joined.iter().filter_map(|point| rim_of.get(point)));
            }
            for &rim in &reached {
                joined.extend(&rims[rim].points);
            }
            rim_of.retain(|_, rim| !reached.contains(rim));
        }
        return changed;
    }
    if !rims.is_empty() {
        return false;
    }
    let mut points: Vec<u32> = faces
        .iter()
        .flat_map(|&face| mesh.face_verts(face as usize).iter().copied())
        .collect();
    points.sort_unstable();
    points.dedup();
    let farthest = |from: Vec3| {
        points.iter().copied().max_by(|&a, &b| {
            let distance = |point: u32| mesh.positions[point as usize].distance_squared(from);
            distance(a).total_cmp(&distance(b))
        })
    };
    let ends = points
        .first()
        .and_then(|&any| farthest(mesh.positions[any as usize]))
        .and_then(|start| Some((start, farthest(mesh.positions[start as usize])?)));
    let Some((start, end)) = ends else {
        return false;
    };
    for edge in route(ground, &[start], &|point| point == end, &is_open).unwrap_or_default() {
        changed |= !std::mem::replace(&mut cuts[edge as usize], true);
    }
    changed
}

/// Parts faces into two halves that look different ways.
fn halve(ground: &Ground<'_>, faces: &[u32], cuts: &mut [bool]) -> bool {
    let mesh = ground.mesh;
    let normals: Vec<Vec3> = faces
        .iter()
        .map(|&face| mesh.face_normal(face as usize))
        .collect();
    let least_like = |to: Vec3| {
        normals
            .iter()
            .copied()
            .min_by(|a, b| a.dot(to).total_cmp(&b.dot(to)))
            .unwrap_or(to)
    };
    let mut middles = [least_like(normals[0]), Vec3::ZERO];
    middles[1] = least_like(middles[0]);
    let mut second: Vec<bool> = Vec::new();
    for _ in 0..HALVING_ROUNDS {
        second = normals
            .iter()
            .map(|normal| normal.dot(middles[1]) > normal.dot(middles[0]))
            .collect();
        for (half, middle) in middles.iter_mut().enumerate() {
            let sum: Vec3 = normals
                .iter()
                .zip(&second)
                .filter(|(_, second)| **second == (half == 1))
                .map(|(normal, _)| *normal)
                .sum();
            *middle = sum.normalize_or(*middle);
        }
    }
    let mut halves = vec![0u8; mesh.face_count()];
    for (&face, second) in faces.iter().zip(&second) {
        halves[face as usize] = 1 + u8::from(*second);
    }
    let mut changed = false;
    for corner in faces.iter().flat_map(|&face| mesh.face(face as usize)) {
        let edge = mesh.corner_edges[corner] as usize;
        if let [a, b] = ground.edge_faces.get(edge) {
            let pair = [halves[*a as usize], halves[*b as usize]];
            if pair.contains(&1) && pair.contains(&2) {
                changed |= !std::mem::replace(&mut cuts[edge], true);
            }
        }
    }
    changed
}

fn is_good(mesh: &Polymesh, chart: &Chart, places: &[Vec2]) -> bool {
    let quality = Quality::of_chart(mesh, chart, places);
    quality.stretch < MOST_STRETCH && quality.turned_over.is_empty()
}

/// A chart seen from the side it faces, for one that cannot be spread.
fn projected(mesh: &Polymesh, chart: &Chart) -> Vec<Vec2> {
    let normals = chart.faces.iter();
    let normal: Vec3 = normals.map(|&face| mesh.face_normal(face as usize)).sum();
    let normal = normal.normalize_or(Vec3::Z);
    let side = normal.any_orthonormal_vector();
    let up = normal.cross(side);
    chart
        .places
        .iter()
        .map(|corners| {
            let point = mesh.corner_verts[corners[0] as usize] as usize;
            let at = mesh.positions[point];
            Vec2::new(at.dot(side), at.dot(up))
        })
        .collect()
}

/// Spreads the listed faces, parted along `cuts`. With `may_cut`, tubes are slit open and
/// charts that do not lie well are cut further, which `cuts` tells afterwards. A chart that
/// cannot be spread is shown from the side it faces.
#[must_use]
pub fn unfold(
    mesh: &Polymesh,
    faces: &[u32],
    cuts: &mut [bool],
    may_cut: bool,
    pins: Option<Pins<'_>>,
) -> Vec<(Chart, Vec<Vec2>)> {
    let ground = Ground::new(mesh);
    let mut laid = Vec::new();
    let mut waiting = faces.to_vec();
    for depth in 0..=DEEPEST {
        let mut again = Vec::new();
        let mut whole = Vec::new();
        for chart in charts(mesh, &waiting, cuts) {
            match may_cut && depth == 0 && slit(&ground, &chart.faces, cuts) {
                true => again.extend(chart.faces),
                false => whole.push(chart),
            }
        }
        let spread = PARALLEL.map(&whole, |chart| {
            let places = flatten(mesh, chart, pins).ok()?;
            Some((is_good(mesh, chart, &places), places))
        });
        for (chart, spread) in whole.into_iter().zip(spread) {
            let is_fine = spread.as_ref().is_some_and(|(is_good, _)| *is_good);
            let may_halve = may_cut && depth < DEEPEST && chart.faces.len() > 1;
            if !is_fine && may_halve && halve(&ground, &chart.faces, cuts) {
                again.extend(chart.faces);
                continue;
            }
            let places = match spread {
                Some((_, places)) => places,
                None => projected(mesh, &chart),
            };
            laid.push((chart, places));
        }
        if again.is_empty() {
            break;
        }
        waiting = again;
    }
    laid
}
