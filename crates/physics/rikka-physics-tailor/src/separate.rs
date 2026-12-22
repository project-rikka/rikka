use glam::{IVec3, Vec3};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::asset::{Anchor, Body, Piece, PieceKind};
use crate::frame::particle_normals;
use crate::geometry::{PointGrid, doubled_area_normal, side_key};

const CELL: f32 = 0.02;
const ROUNDS: usize = 24;
const STEP: f32 = 0.001;
const AROUND: f32 = 0.03;
const WORN_OUTSIDE: f32 = 0.002;

struct Buckets {
    cells: FxHashMap<IVec3, Vec<u32>>,
}

impl Buckets {
    fn new<const N: usize>(items: &[[Vec3; N]]) -> Buckets {
        let mut cells: FxHashMap<IVec3, Vec<u32>> = FxHashMap::default();
        for (index, corners) in items.iter().enumerate() {
            for cell in covered(corners) {
                cells.entry(cell).or_default().push(index as u32);
            }
        }
        Buckets { cells }
    }

    fn near<const N: usize>(&self, corners: &[Vec3; N], near: &mut Vec<u32>) {
        near.clear();
        for cell in covered(corners) {
            near.extend(self.cells.get(&cell).into_iter().flatten());
        }
        near.sort_unstable();
        near.dedup();
    }
}

fn covered<const N: usize>(corners: &[Vec3; N]) -> impl Iterator<Item = IVec3> + use<N> {
    let (low, high) = corners
        .iter()
        .fold((Vec3::MAX, Vec3::MIN), |(low, high), corner| {
            (low.min(*corner), high.max(*corner))
        });
    let from = (low / CELL).floor().as_ivec3();
    let to = (high / CELL).floor().as_ivec3();
    (from.x..=to.x).flat_map(move |x| {
        (from.y..=to.y).flat_map(move |y| (from.z..=to.z).map(move |z| IVec3::new(x, y, z)))
    })
}

fn edges(triangles: impl Iterator<Item = [u32; 3]>) -> Vec<[u32; 2]> {
    let mut edges: Vec<[u32; 2]> = triangles
        .flat_map(|[a, b, c]| [side_key(a, b), side_key(b, c), side_key(c, a)])
        .map(<[u32; 2]>::from)
        .collect();
    edges.sort_unstable();
    edges.dedup();
    edges
}

fn pierces([p, q]: [Vec3; 2], corners: [Vec3; 3]) -> bool {
    let [a, b, c] = corners;
    let normal = doubled_area_normal(corners);
    let (above, below) = ((p - a).dot(normal), (q - a).dot(normal));
    if above * below >= 0.0 {
        return false;
    }
    let hit = p + (q - p) * (above / (above - below));
    [(a, b), (b, c), (c, a)]
        .iter()
        .all(|(from, to)| (*to - *from).cross(hit - *from).dot(normal) > 0.0)
}

fn ways_out(body: &Body, triangles: &[[u32; 3]], pieces: &[Piece]) -> Vec<Vec3> {
    let cloth: Vec<Vec3> = pieces
        .iter()
        .filter(|piece| piece.kind == PieceKind::Sheet)
        .flat_map(|piece| piece.particles.iter().map(|particle| particle.rest))
        .collect();
    let rest: Vec<Vec3> = body.vertices.iter().map(|vertex| vertex.rest).collect();
    let grid = PointGrid::new((0..).zip(cloth.iter().copied()), AROUND);
    particle_normals(&rest, triangles)
        .into_iter()
        .zip(&rest)
        .map(|(normal, at)| {
            let (sum, count) = grid
                .near(*at, AROUND)
                .map(|index| cloth[index as usize] - *at)
                .filter(|away| away.length() <= AROUND)
                .fold((0.0, 0u32), |(sum, count), away| {
                    (sum + away.dot(normal), count + 1)
                });
            let height = sum / count.max(1) as f32 + WORN_OUTSIDE;
            -normal * height.signum() * STEP
        })
        .collect()
}

pub(crate) fn separate(body: &mut Body, pieces: &[Piece]) {
    let mut faces: Vec<[Vec3; 3]> = Vec::new();
    let mut spans: Vec<[Vec3; 2]> = Vec::new();
    for piece in pieces.iter().filter(|piece| piece.kind == PieceKind::Sheet) {
        let rest = |corner: u32| piece.particles[corner as usize].rest;
        faces.extend(piece.triangles.iter().map(|corners| corners.map(rest)));
        spans.extend(
            edges(piece.triangles.iter().copied())
                .into_iter()
                .map(|ends| ends.map(rest)),
        );
    }
    if faces.is_empty() {
        return;
    }
    let held: FxHashSet<u32> = pieces
        .iter()
        .flat_map(|piece| &piece.particles)
        .filter_map(|particle| match particle.anchor {
            Anchor::Surface { triangle, .. } => Some(body.triangles[triangle as usize]),
            Anchor::Skinned { .. } => None,
        })
        .flatten()
        .collect();
    let near_faces = Buckets::new(&faces);
    let near_spans = Buckets::new(&spans);
    let triangles: Vec<[u32; 3]> = body.surfaces().collect();
    let borders = edges(triangles.iter().copied());
    let mut ways = None;
    let mut near = Vec::new();
    for _ in 0..ROUNDS {
        let mut crossed = FxHashSet::default();
        for corners in &triangles {
            let at = corners.map(|corner| body.vertices[corner as usize].rest);
            near_spans.near(&at, &mut near);
            if near.iter().any(|&span| pierces(spans[span as usize], at)) {
                crossed.extend(corners);
            }
        }
        for ends in &borders {
            let at = ends.map(|end| body.vertices[end as usize].rest);
            near_faces.near(&at, &mut near);
            if near.iter().any(|&face| pierces(at, faces[face as usize])) {
                crossed.extend(ends);
            }
        }
        if crossed.is_empty() {
            return;
        }
        let ways = ways.get_or_insert_with(|| ways_out(body, &triangles, pieces));
        for vertex in crossed.difference(&held) {
            body.vertices[*vertex as usize].rest += ways[*vertex as usize];
        }
    }
}
