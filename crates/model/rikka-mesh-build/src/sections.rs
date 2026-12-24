use glam::{Quat, Vec2, Vec3};

use crate::error::{Error, Result};
use crate::sheet::{Cap, Sheet};

/// A closed outline around a middle. Width runs along x, depth along y.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ring {
    pub width: f32,
    pub depth: f32,
    /// 2 is an ellipse, larger is boxier, 1 is a diamond.
    pub roundness: f32,
}

impl Ring {
    #[must_use]
    pub fn point(&self, share: f32) -> Vec2 {
        let (sin, cos) = (share * std::f32::consts::TAU).sin_cos();
        let power = 2.0 / self.roundness.max(0.1);
        let bend = |value: f32| value.signum() * value.abs().powf(power);
        let clean = |value: f32| if value.abs() < 1e-6 { 0.0 } else { value };
        Vec2::new(
            bend(clean(cos)) * self.width * 0.5,
            bend(clean(sin)) * self.depth * 0.5,
        )
    }
}

/// Where a section stands: x and y lie in its plane, z points along the way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub origin: Vec3,
    pub turn: Quat,
}

impl Frame {
    #[must_use]
    pub fn place(&self, point: Vec2) -> Vec3 {
        self.origin + self.turn * point.extend(0.0)
    }
}

fn catmull_rom(points: &[Vec3], at: f32, closed: bool) -> Vec3 {
    let count = points.len();
    let spans = if closed { count } else { count - 1 };
    let at = at.clamp(0.0, spans as f32);
    let span = (at.floor() as usize).min(spans - 1);
    let share = at - span as f32;
    let get = |index: isize| match closed {
        true => points[index.rem_euclid(count as isize) as usize],
        false if index < 0 => points[0] * 2.0 - points[1],
        false if index as usize >= count => points[count - 1] * 2.0 - points[count - 2],
        false => points[index as usize],
    };
    let span = span as isize;
    let [a, b, c, d] = [span - 1, span, span + 1, span + 2].map(get);
    let (two, three) = (share * share, share * share * share);
    0.5 * (b * 2.0
        + (c - a) * share
        + (a * 2.0 - b * 5.0 + c * 4.0 - d) * two
        + (b * 3.0 - a - c * 3.0 + d) * three)
}

/// A smooth curve through the points, with `count` points at even distances.
pub fn resampled(points: &[Vec3], count: usize, closed: bool) -> Result<Vec<Vec3>> {
    let needed = if closed { 3 } else { 2 };
    if points.len() < needed || count < needed {
        return Err(Error::TooFew {
            what: "points of a path",
            needed,
            given: points.len().min(count),
        });
    }
    const FINE: usize = 16;
    let spans = if closed {
        points.len()
    } else {
        points.len() - 1
    };
    let dense: Vec<Vec3> = (0..=spans * FINE)
        .map(|step| catmull_rom(points, step as f32 / FINE as f32, closed))
        .collect();
    let mut along = vec![0.0f32];
    for pair in dense.windows(2) {
        along.push(along[along.len() - 1] + pair[0].distance(pair[1]));
    }
    let total = along[along.len() - 1];
    let gaps = if closed { count } else { count - 1 };
    Ok((0..count)
        .map(|index| {
            let wanted = total * index as f32 / gaps as f32;
            let after = along
                .partition_point(|&length| length < wanted)
                .clamp(1, dense.len() - 1);
            let span = (along[after] - along[after - 1]).max(f32::MIN_POSITIVE);
            dense[after - 1].lerp(dense[after], (wanted - along[after - 1]) / span)
        })
        .collect())
}

/// Frames that follow a path without twisting. `up` is where y points at the start.
#[must_use]
pub fn frames_along(path: &[Vec3], up: Option<Vec3>, closed: bool) -> Vec<Frame> {
    let count = path.len();
    let tangent = |at: usize| {
        let (before, after) = match closed {
            true => ((at + count - 1) % count, (at + 1) % count),
            false => (at.saturating_sub(1), (at + 1).min(count - 1)),
        };
        (path[after] - path[before]).normalize_or(Vec3::Y)
    };
    let first = tangent(0);
    let wished = up.unwrap_or(match first.y.abs() > 0.9 {
        true => Vec3::Z,
        false => Vec3::Y,
    });
    let mut side = wished
        .cross(first)
        .try_normalize()
        .unwrap_or_else(|| first.any_orthonormal_vector());
    let mut last = first;
    (0..count)
        .map(|at| {
            let along = tangent(at);
            side = Quat::from_rotation_arc(last, along) * side;
            side = (side - along * side.dot(along)).normalize_or(along.any_orthonormal_vector());
            last = along;
            let axes = glam::Mat3::from_cols(side, along.cross(side), along);
            Frame {
                origin: path[at],
                turn: Quat::from_mat3(&axes),
            }
        })
        .collect()
}

/// Joins outlines, each with the same number of points, into one skin. `rows` more than the
/// sections are laid on a smooth curve through them.
pub fn loft(
    sections: &[Vec<Vec3>],
    rows: Option<usize>,
    ringed: bool,
    start: Cap,
    end: Cap,
) -> Result<Sheet> {
    let width = sections.iter().map(Vec::len).max().unwrap_or(0);
    let wanted = rows.unwrap_or(sections.len()).max(sections.len());
    let full: Vec<Vec<Vec3>> = sections
        .iter()
        .map(|section| match section.len() {
            1 => vec![section[0]; width],
            _ => section.clone(),
        })
        .collect();
    if let Some((section, row)) = full.iter().enumerate().find(|(_, row)| row.len() != width) {
        return Err(Error::UnevenSections {
            section,
            given: row.len(),
            expected: width,
        });
    }
    if wanted == sections.len() {
        return Ok(Sheet {
            rows: sections.to_vec(),
            ringed,
            looped: false,
            start,
            end,
        });
    }
    if full.len() < 2 {
        return Err(Error::TooFew {
            what: "sections",
            needed: 2,
            given: full.len(),
        });
    }
    let spans = full.len() - 1;
    let columns: Vec<Vec<Vec3>> = (0..width)
        .map(|column| full.iter().map(|row| row[column]).collect())
        .collect();
    let rows = (0..wanted)
        .map(|row| {
            let at = row as f32 * spans as f32 / (wanted - 1) as f32;
            let ends = [(0, 0), (wanted - 1, spans)];
            match ends.iter().find(|(end, _)| *end == row) {
                Some(&(_, section)) => sections[section].clone(),
                None => columns
                    .iter()
                    .map(|column| catmull_rom(column, at, false))
                    .collect(),
            }
        })
        .collect();
    Ok(Sheet {
        rows,
        ringed,
        looped: false,
        start,
        end,
    })
}

/// Sweeps outlines along a path. `outline` answers the section at a share of the way.
pub fn tube(
    path: &[Vec3],
    up: Option<Vec3>,
    closed: bool,
    outline: &dyn Fn(f32) -> Vec<Vec2>,
    start: Cap,
    end: Cap,
) -> Sheet {
    let frames = frames_along(path, up, closed);
    let last = (frames.len().max(2) - 1) as f32;
    let rows = frames
        .iter()
        .enumerate()
        .map(|(at, frame)| {
            let mut points: Vec<Vec3> = outline(at as f32 / last)
                .into_iter()
                .map(|point| frame.place(point))
                .collect();
            let is_tip = points
                .iter()
                .all(|point| point.distance_squared(points[0]) < 1e-12);
            if is_tip {
                points.truncate(1);
            }
            points
        })
        .collect();
    Sheet {
        rows,
        ringed: true,
        looped: closed,
        start,
        end,
    }
}

/// Turns an outline of radius and height around the vertical axis through `middle`.
#[must_use]
pub fn revolve(outline: &[Vec2], middle: Vec3, segments: usize, closed: bool) -> Sheet {
    let rows = outline
        .iter()
        .map(|point| match point.x.abs() < 1e-6 {
            true => vec![middle + Vec3::Y * point.y],
            false => (0..segments)
                .map(|segment| {
                    let angle = -std::f32::consts::TAU * segment as f32 / segments as f32;
                    let (sin, cos) = angle.sin_cos();
                    middle + Vec3::new(cos * point.x, point.y, sin * point.x)
                })
                .collect(),
        })
        .collect();
    Sheet {
        rows,
        ringed: true,
        looped: closed,
        start: Cap::Open,
        end: Cap::Open,
    }
}
