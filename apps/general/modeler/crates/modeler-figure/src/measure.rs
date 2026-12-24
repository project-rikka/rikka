use std::collections::BTreeMap;

use glam::Vec3;
use rikka_model_core::Bounds;

/// One closed or open line where a plane cuts a surface.
#[derive(Clone, Debug)]
pub struct Loop {
    pub low: Vec3,
    pub high: Vec3,
    pub length: f32,
    pub closed: bool,
    pub points: Vec<Vec3>,
}

/// Everything a plane cuts, the longest line first.
#[derive(Clone, Debug)]
pub struct Section {
    pub at: f32,
    pub loops: Vec<Loop>,
}

fn cut(positions: &[Vec3], triangles: &[[u32; 3]], axis: usize, at: f32) -> Vec<Loop> {
    let side = |point: u32| match positions[point as usize][axis] - at {
        0.0 => f32::MIN_POSITIVE,
        side => side,
    };
    let mut joined: BTreeMap<[u32; 2], Vec<[u32; 2]>> = BTreeMap::new();
    for triangle in triangles {
        let crossed: Vec<[u32; 2]> = [[0, 1], [1, 2], [2, 0]]
            .into_iter()
            .map(|[a, b]| [triangle[a], triangle[b]])
            .filter(|&[a, b]| (side(a) > 0.0) != (side(b) > 0.0))
            .map(|[a, b]| [a.min(b), a.max(b)])
            .collect();
        if let [a, b] = crossed[..] {
            joined.entry(a).or_default().push(b);
            joined.entry(b).or_default().push(a);
        }
    }
    let place = |[a, b]: [u32; 2]| {
        let (from, to) = (positions[a as usize], positions[b as usize]);
        from.lerp(to, side(a) / (side(a) - side(b)))
    };
    let mut loops = Vec::new();
    let ends: Vec<[u32; 2]> = joined
        .iter()
        .filter(|(_, next)| next.len() == 1)
        .map(|(edge, _)| *edge)
        .collect();
    let mut starts = ends.into_iter();
    while let Some(start) = starts
        .find(|edge| joined.contains_key(edge))
        .or_else(|| joined.keys().next().copied())
    {
        let mut points = vec![place(start)];
        let mut here = start;
        let mut closed = false;
        while let Some(next) = joined.get_mut(&here).and_then(Vec::pop) {
            if let Some(back) = joined.get_mut(&next)
                && let Some(index) = back.iter().position(|edge| *edge == here)
            {
                back.swap_remove(index);
            }
            if joined.get(&here).is_some_and(Vec::is_empty) {
                joined.remove(&here);
            }
            if next == start {
                closed = true;
                break;
            }
            points.push(place(next));
            here = next;
        }
        joined.remove(&here);
        joined.remove(&start);
        let bounds = Bounds::from_points(points.iter().copied());
        let around: f32 = points
            .windows(2)
            .map(|pair| pair[0].distance(pair[1]))
            .sum();
        let back = match closed {
            true => points[points.len() - 1].distance(points[0]),
            false => 0.0,
        };
        loops.push(Loop {
            low: bounds.min,
            high: bounds.max,
            length: around + back,
            closed,
            points,
        });
    }
    loops.retain(|line| line.length > 1e-5);
    loops.sort_by(|a, b| b.length.total_cmp(&a.length));
    loops
}

/// Cuts a surface with planes across an axis: 0 for x, 1 for y, 2 for z.
#[must_use]
pub fn sections(
    positions: &[Vec3],
    triangles: &[[u32; 3]],
    axis: usize,
    at: &[f32],
) -> Vec<Section> {
    at.iter()
        .map(|&at| Section {
            at,
            loops: cut(positions, triangles, axis, at),
        })
        .collect()
}
