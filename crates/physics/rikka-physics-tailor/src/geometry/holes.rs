use glam::Vec3;
use rustc_hash::FxHashMap;

use super::area;

pub(crate) type Sides = FxHashMap<(u32, u32), Vec<u32>>;

#[derive(Clone, Copy, Debug)]
pub(crate) struct HoleLimit {
    pub(crate) sides: usize,
    pub(crate) perimeter: f32,
}

pub(crate) fn side_key(a: u32, b: u32) -> (u32, u32) {
    (a.min(b), a.max(b))
}

pub(crate) fn sides_of(triangles: &[[u32; 3]]) -> Sides {
    let mut sides: Sides = FxHashMap::default();
    for (index, triangle) in triangles.iter().enumerate() {
        add_sides(&mut sides, index, *triangle);
    }
    sides
}

fn add_sides(sides: &mut Sides, index: usize, triangle: [u32; 3]) {
    for side in 0..3 {
        sides
            .entry(side_key(triangle[side], triangle[(side + 1) % 3]))
            .or_default()
            .push(index as u32);
    }
}

pub(crate) fn quality(corners: [Vec3; 3]) -> f32 {
    let longest = corners[0]
        .distance_squared(corners[1])
        .max(corners[1].distance_squared(corners[2]))
        .max(corners[2].distance_squared(corners[0]));
    if longest > 1e-14 {
        area(corners) * 2.0 / longest / 0.866
    } else {
        0.0
    }
}

pub(crate) fn fill_holes(positions: &[Vec3], triangles: &mut Vec<[u32; 3]>, limit: HoleLimit) {
    let mut sides = sides_of(triangles);
    for hole in loops(triangles, &sides) {
        let perimeter: f32 = (0..hole.len())
            .map(|at| {
                positions[hole[at] as usize]
                    .distance(positions[hole[(at + 1) % hole.len()] as usize])
            })
            .sum();
        if hole.len() > limit.sides || perimeter > limit.perimeter {
            continue;
        }
        let first = triangles.len();
        let mut open = hole;
        while open.len() >= 3 {
            let count = open.len();
            let ear = (0..count)
                .filter(|at| {
                    let before = open[(at + count - 1) % count];
                    let after = open[(at + 1) % count];
                    count == 3 || !sides.contains_key(&side_key(before, after))
                })
                .map(|at| {
                    let corners = [
                        open[(at + 1) % count],
                        open[at],
                        open[(at + count - 1) % count],
                    ];
                    (
                        quality(corners.map(|corner| positions[corner as usize])),
                        at,
                        corners,
                    )
                })
                .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
            let Some((quality, at, corners)) = ear else {
                break;
            };
            if quality <= 0.0 {
                break;
            }
            triangles.push(corners);
            open.remove(at);
        }
        for (index, triangle) in triangles.iter().enumerate().skip(first) {
            add_sides(&mut sides, index, *triangle);
        }
    }
}

fn loops(triangles: &[[u32; 3]], sides: &Sides) -> Vec<Vec<u32>> {
    let mut next: FxHashMap<u32, u32> = FxHashMap::default();
    let mut starts: Vec<u32> = Vec::new();
    for triangle in triangles {
        for side in 0..3 {
            let (a, b) = (triangle[side], triangle[(side + 1) % 3]);
            if sides[&side_key(a, b)].len() == 1 {
                next.insert(a, b);
                starts.push(a);
            }
        }
    }
    starts.sort_unstable();
    let mut visited: FxHashMap<u32, bool> = FxHashMap::default();
    let mut found = Vec::new();
    for start in starts {
        if visited.contains_key(&start) {
            continue;
        }
        let mut walk = vec![start];
        visited.insert(start, true);
        let mut at = start;
        let closed = loop {
            let Some(&after) = next.get(&at) else {
                break false;
            };
            if after == start {
                break true;
            }
            if visited.insert(after, true).is_some() {
                break false;
            }
            walk.push(after);
            at = after;
        };
        if closed {
            found.push(walk);
        }
    }
    found
}
