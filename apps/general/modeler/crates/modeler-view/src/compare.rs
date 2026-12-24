use glam::{Vec2, Vec3};
use modeler_figure::Surface;
use modeler_project::{Reference, content_of};
use rikka_image::Image;

use crate::shot::Shot;
use crate::studio::Picture;

const ROWS: usize = 14;
const MODEL_ONLY: [f32; 3] = [255.0, 60.0, 40.0];
const REFERENCE_ONLY: [f32; 3] = [40.0, 110.0, 255.0];

/// From where to where something reaches across one height, in metres along the view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    /// The height, along the upright axis of the view.
    pub at: f32,
    pub model: Option<[f32; 2]>,
    pub reference: Option<[f32; 2]>,
}

/// How far the outline of the model lies from that of a reference.
#[derive(Clone, Debug, PartialEq)]
pub struct Comparison {
    /// The share both cover of all that either covers.
    pub overlap: f32,
    pub spans: Vec<Span>,
}

/// Which pixels of a view the surfaces cover.
#[must_use]
pub fn silhouette(surfaces: &[Surface], shot: &Shot) -> Vec<bool> {
    let (width, height) = (shot.size.width as usize, shot.size.height as usize);
    let mut mask = vec![false; width * height];
    for surface in surfaces {
        let seen: Vec<Vec2> = surface
            .positions
            .iter()
            .map(|position| shot.pixel(*position))
            .collect();
        for triangle in &surface.triangles {
            let [a, b, c] = triangle.map(|point| seen[point as usize]);
            let area = (b - a).perp_dot(c - a);
            if area.abs() < 1e-9 {
                continue;
            }
            let low = a.min(b).min(c).floor().max(Vec2::ZERO);
            let high = a.max(b).max(c).ceil();
            let high = high.min(Vec2::new(width as f32, height as f32));
            for y in low.y as usize..high.y.max(0.0) as usize {
                for x in low.x as usize..high.x.max(0.0) as usize {
                    let at = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                    let inside = [(a, b), (b, c), (c, a)]
                        .into_iter()
                        .all(|(from, to)| (to - from).perp_dot(at - from) * area.signum() >= 0.0);
                    if inside {
                        mask[y * width + x] = true;
                    }
                }
            }
        }
    }
    mask
}

fn wanted(shot: &Shot, reference: &Reference, image: &Image) -> Vec<bool> {
    let content = content_of(image);
    let (width, height) = image.dimensions();
    let view = &reference.view;
    let turn = view.turn.inverse();
    (0..shot.size.height)
        .flat_map(|y| (0..shot.size.width).map(move |x| (x, y)))
        .map(|(x, y)| {
            let place = shot.place(Vec2::new(x as f32 + 0.5, y as f32 + 0.5));
            let flat = turn * (place - view.center);
            let u = (flat.x / view.width + 0.5) * width as f32;
            let v = (0.5 - flat.y / view.height) * height as f32;
            u >= 0.0
                && v >= 0.0
                && u < width as f32
                && v < height as f32
                && content[v as usize * width as usize + u as usize]
        })
        .collect()
}

/// Compares outlines, and tints the picture where only one of the two is: red for the model,
/// blue for the reference.
pub fn compare(
    picture: &mut Picture,
    shot: &Shot,
    surfaces: &[Surface],
    reference: &Reference,
    image: &Image,
) -> Comparison {
    let model = silhouette(surfaces, shot);
    let wanted = wanted(shot, reference, image);
    let (mut both, mut either) = (0usize, 0usize);
    for (index, (model, wanted)) in model.iter().zip(&wanted).enumerate() {
        both += usize::from(*model && *wanted);
        either += usize::from(*model || *wanted);
        let tint = match (model, wanted) {
            (true, false) => MODEL_ONLY,
            (false, true) => REFERENCE_ONLY,
            _ => continue,
        };
        for (channel, tint) in picture.rgba[index * 4..index * 4 + 3].iter_mut().zip(tint) {
            *channel = (f32::from(*channel) * 0.45 + tint * 0.55) as u8;
        }
    }
    let width = shot.size.width as usize;
    let filled: Vec<usize> = (0..shot.size.height as usize)
        .filter(|row| {
            let range = row * width..(row + 1) * width;
            model[range.clone()].contains(&true) || wanted[range].contains(&true)
        })
        .collect();
    let (right, up) = (shot.turn * Vec3::X, shot.turn * Vec3::Y);
    let span = |mask: &[bool], row: usize| {
        let line = &mask[row * width..(row + 1) * width];
        let first = line.iter().position(|filled| *filled)?;
        let last = line.iter().rposition(|filled| *filled)? + 1;
        let across = |x: usize| shot.place(Vec2::new(x as f32, row as f32 + 0.5)).dot(right);
        Some([across(first), across(last)])
    };
    let spans = match (filled.first(), filled.last()) {
        (Some(&first), Some(&last)) => (0..ROWS)
            .map(|index| {
                let share = (index as f32 + 0.5) / ROWS as f32;
                let row = first + ((last - first) as f32 * share) as usize;
                Span {
                    at: shot.place(Vec2::new(0.0, row as f32 + 0.5)).dot(up),
                    model: span(&model, row),
                    reference: span(&wanted, row),
                }
            })
            .collect(),
        _ => Vec::new(),
    };
    Comparison {
        overlap: both as f32 / either.max(1) as f32,
        spans,
    }
}
