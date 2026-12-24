use glam::Vec3;
use rikka_polymesh::Polymesh;

use crate::chains::Chain;
use crate::error::{Error, Result};
use crate::rework::{NewCorner, Rework, Reworked};

/// The faces that close a hole.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Filling {
    /// Quads in rows, for rims with an even number of points.
    #[default]
    Grid,
    /// Triangles around a point in the middle.
    Fan,
    /// One polygon.
    Polygon,
}

fn position(mesh: &Polymesh, point: u32) -> Vec3 {
    mesh.positions[point as usize]
}

/// Closes a hole with faces that run on from the ones around it.
pub fn fill(mesh: &Polymesh, rim: &Chain, filling: Filling) -> Result<Reworked> {
    if !rim.closed {
        return Err(Error::OpenRim);
    }
    let count = rim.points.len();
    if count < 3 {
        return Err(Error::TooFew {
            what: "rim points",
            needed: 3,
            given: count,
        });
    }
    let mut ring = rim.points.clone();
    ring.reverse();
    let like = face_beside(mesh, rim);
    let mut rework = Rework::new(mesh.clone());
    match filling {
        Filling::Polygon => {
            rework.add_face(like, ring.into_iter().map(NewCorner::at).collect());
        }
        Filling::Fan => {
            let share = 1.0 / count as f32;
            let sources: Vec<(u32, f32)> = ring.iter().map(|&point| (point, share)).collect();
            let middle = rework.point_between(&sources);
            for at in 0..count {
                rework.add_face(
                    like,
                    [ring[at], ring[(at + 1) % count], middle]
                        .map(NewCorner::at)
                        .to_vec(),
                );
            }
        }
        Filling::Grid => fill_grid(mesh, &mut rework, &ring, like)?,
    }
    Ok(rework.finish())
}

fn face_beside(mesh: &Polymesh, rim: &Chain) -> Option<usize> {
    let [a, b] = rim.edges().next()?;
    (0..mesh.face_count()).find(|&face| {
        let verts = mesh.face_verts(face);
        verts
            .iter()
            .enumerate()
            .any(|(at, &point)| point == a && verts[(at + 1) % verts.len()] == b)
    })
}

fn fill_grid(
    mesh: &Polymesh,
    rework: &mut Rework,
    ring: &[u32],
    like: Option<usize>,
) -> Result<()> {
    let count = ring.len();
    if count < 4 || !count.is_multiple_of(2) {
        return Err(Error::OddRim(count));
    }
    let half = count / 2;
    let (columns, start) = best_corners(mesh, ring);
    let rows = half - columns;
    let at = |index: usize| ring[(start + index) % count];
    let mut grid = vec![vec![0u32; columns + 1]; rows + 1];
    for column in 0..=columns {
        grid[0][column] = at(column);
        grid[rows][columns - column] = at(half + column);
    }
    for row in 0..=rows {
        grid[row][columns] = at(columns + row);
        grid[rows - row][0] = at(half + columns + row);
    }
    let corners = [
        grid[0][0],
        grid[0][columns],
        grid[rows][0],
        grid[rows][columns],
    ];
    for row in 1..rows {
        for column in 1..columns {
            let (u, v) = (column as f32 / columns as f32, row as f32 / rows as f32);
            let edges = [
                (grid[0][column], 1.0 - v),
                (grid[rows][column], v),
                (grid[row][0], 1.0 - u),
                (grid[row][columns], u),
            ];
            let coons = edges
                .iter()
                .map(|&(point, weight)| position(mesh, point) * weight)
                .sum::<Vec3>()
                - position(mesh, corners[0]) * (1.0 - u) * (1.0 - v)
                - position(mesh, corners[1]) * u * (1.0 - v)
                - position(mesh, corners[2]) * (1.0 - u) * v
                - position(mesh, corners[3]) * u * v;
            let halves = edges.map(|(point, weight)| (point, weight * 0.5));
            let point = rework.point_between(&halves);
            rework.move_point(point, coons);
            grid[row][column] = point;
        }
    }
    for row in 0..rows {
        for column in 0..columns {
            rework.add_face(
                like,
                [
                    grid[row][column],
                    grid[row][column + 1],
                    grid[row + 1][column + 1],
                    grid[row + 1][column],
                ]
                .map(NewCorner::at)
                .to_vec(),
            );
        }
    }
    Ok(())
}

fn best_corners(mesh: &Polymesh, ring: &[u32]) -> (usize, usize) {
    let count = ring.len();
    let half = count / 2;
    let sharpness: Vec<f32> = (0..count)
        .map(|at| {
            let here = position(mesh, ring[at]);
            let before = position(mesh, ring[(at + count - 1) % count]) - here;
            let after = position(mesh, ring[(at + 1) % count]) - here;
            1.0 + before.normalize_or_zero().dot(after.normalize_or_zero())
        })
        .collect();
    let mut best = (half / 2, 0, f32::NEG_INFINITY);
    let spans = (1..half).filter(|&columns| columns.abs_diff(half - columns) <= half / 2);
    for columns in spans {
        let uneven = columns.abs_diff(half - columns) as f32 / half as f32;
        for start in 0..count {
            let score = [0, columns, half, half + columns]
                .iter()
                .map(|offset| sharpness[(start + offset) % count])
                .sum::<f32>()
                - uneven * 0.5;
            if score > best.2 + 1e-4 {
                best = (columns, start, score);
            }
        }
    }
    (best.0.max(1), best.1)
}

/// Joins two rims with bands of quads, and triangles where one has more points.
pub fn bridge(mesh: &Polymesh, first: &Chain, second: &Chain, segments: u32) -> Result<Reworked> {
    if first.closed != second.closed {
        return Err(Error::MixedRims);
    }
    let closed = first.closed;
    let needed = if closed { 3 } else { 2 };
    for chain in [first, second] {
        if chain.points.len() < needed {
            return Err(Error::TooFew {
                what: "rim points",
                needed,
                given: chain.points.len(),
            });
        }
    }
    let near = first.points.clone();
    let mut far = second.points.clone();
    far.reverse();
    if closed {
        align(mesh, &near, &mut far);
    }
    let like = face_beside(mesh, first);
    let mut rework = Rework::new(mesh.clone());
    let segments = segments.max(1);
    let mut rows = vec![near.clone()];
    let near_at = lengths(mesh, &near, closed);
    let far_at = lengths(mesh, &far, closed);
    for segment in 1..segments {
        let share = segment as f32 / segments as f32;
        let row = near
            .iter()
            .zip(&near_at)
            .map(|(&point, &along)| {
                let (a, b, between) = locate(&far, &far_at, along, closed);
                rework.point_between(&[
                    (point, 1.0 - share),
                    (a, share * (1.0 - between)),
                    (b, share * between),
                ])
            })
            .collect();
        rows.push(row);
    }
    for pair in rows.windows(2) {
        let count = pair[0].len();
        for at in 0..count - usize::from(!closed) {
            let next = (at + 1) % count;
            rework.add_face(
                like,
                [pair[0][next], pair[0][at], pair[1][at], pair[1][next]]
                    .map(NewCorner::at)
                    .to_vec(),
            );
        }
    }
    zip(
        &mut rework,
        &rows[rows.len() - 1],
        &near_at,
        &far,
        &far_at,
        closed,
        like,
    );
    Ok(rework.finish())
}

fn align(mesh: &Polymesh, near: &[u32], far: &mut [u32]) {
    let (near_count, far_count) = (near.len(), far.len());
    let cost = |shift: usize| -> f32 {
        (0..near_count)
            .map(|at| {
                let other = far[(at * far_count / near_count + shift) % far_count];
                position(mesh, near[at]).distance_squared(position(mesh, other))
            })
            .sum()
    };
    let best = (0..far_count)
        .min_by(|&a, &b| cost(a).total_cmp(&cost(b)))
        .unwrap_or(0);
    far.rotate_left(best);
}

fn lengths(mesh: &Polymesh, points: &[u32], closed: bool) -> Vec<f32> {
    let mut along = vec![0.0f32];
    for pair in points.windows(2) {
        let last = along[along.len() - 1];
        along.push(last + position(mesh, pair[0]).distance(position(mesh, pair[1])));
    }
    let mut total = along[along.len() - 1];
    if closed {
        total += position(mesh, points[points.len() - 1]).distance(position(mesh, points[0]));
    }
    let total = total.max(f32::MIN_POSITIVE);
    along.iter().map(|length| length / total).collect()
}

fn locate(points: &[u32], along: &[f32], at: f32, closed: bool) -> (u32, u32, f32) {
    let after = along.partition_point(|&length| length <= at);
    let before = after.saturating_sub(1);
    let (next, end) = match (after < points.len(), closed) {
        (true, _) => (points[after], along[after]),
        (false, true) => (points[0], 1.0),
        (false, false) => return (points[before], points[before], 0.0),
    };
    let span = (end - along[before]).max(f32::MIN_POSITIVE);
    (points[before], next, (at - along[before]) / span)
}

fn zip(
    rework: &mut Rework,
    near: &[u32],
    near_at: &[f32],
    far: &[u32],
    far_at: &[f32],
    closed: bool,
    like: Option<usize>,
) {
    let end = |points: &[u32]| points.len() - usize::from(!closed);
    let (near_end, far_end) = (end(near), end(far));
    let reach = |along: &[f32], at: usize| along.get(at).copied().unwrap_or(1.0);
    let (mut a, mut b) = (0, 0);
    while a < near_end || b < far_end {
        let (near_next, far_next) = (reach(near_at, a + 1), reach(far_at, b + 1));
        let near_step = 0.5 / near_end.max(far_end) as f32;
        let together = near.len() == far.len() || (near_next - far_next).abs() < near_step;
        let (here, there) = (near[a % near.len()], far[b % far.len()]);
        let corners = if a < near_end && b < far_end && together {
            a += 1;
            b += 1;
            vec![near[a % near.len()], here, there, far[b % far.len()]]
        } else if b >= far_end || (a < near_end && near_next <= far_next) {
            a += 1;
            vec![near[a % near.len()], here, there]
        } else {
            b += 1;
            vec![here, there, far[b % far.len()]]
        };
        rework.add_face(like, corners.into_iter().map(NewCorner::at).collect());
    }
}
