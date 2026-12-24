use std::sync::Arc;

use glam::{Quat, Vec2, Vec3};
use rikka_image::Image;
use rikka_model_core::Bounds;
use rikka_rk3d::PaintView;

const DIFFERENT: u32 = 36;

/// A place in a picture and the place of the model it shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchor {
    /// From the top left corner, in pixels.
    pub pixel: Vec2,
    pub at: Vec3,
}

/// Where a picture has something on it, in pixels.
struct Content {
    low: Vec2,
    high: Vec2,
}

/// A picture the model is made after, hung up in front of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Reference {
    pub name: String,
    pub bytes: Arc<[u8]>,
    pub size: [u32; 2],
    pub view: PaintView,
}

/// Which pixels differ from the background: from clear ones, or from the color of the corners.
#[must_use]
pub fn content_of(image: &Image) -> Vec<bool> {
    let (width, height) = image.dimensions();
    let pixels = image.rgba8();
    let at = |x: u32, y: u32| {
        let start = (y as usize * width as usize + x as usize) * 4;
        [
            pixels[start],
            pixels[start + 1],
            pixels[start + 2],
            pixels[start + 3],
        ]
    };
    let corners = [
        at(0, 0),
        at(width - 1, 0),
        at(0, height - 1),
        at(width - 1, height - 1),
    ];
    let is_clear = corners.iter().filter(|corner| corner[3] < 128).count() >= 2;
    let distance = |a: [u8; 4], b: [u8; 4]| -> u32 {
        (0..3)
            .map(|channel| u32::from(a[channel].abs_diff(b[channel])))
            .sum()
    };
    pixels
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&pixel| match is_clear {
            true => pixel[3] >= 128,
            false => corners
                .iter()
                .all(|corner| distance(*corner, pixel) > DIFFERENT),
        })
        .collect()
}

fn bounds_of(image: &Image) -> Option<Content> {
    let (width, height) = image.dimensions();
    let mask = content_of(image);
    let least = (width / 200).max(1) as usize;
    let rows: Vec<u32> = (0..height)
        .filter(|&y| {
            let start = y as usize * width as usize;
            let row = &mask[start..start + width as usize];
            row.iter().filter(|filled| **filled).count() >= least
        })
        .collect();
    let least = (height / 200).max(1) as usize;
    let columns: Vec<u32> = (0..width)
        .filter(|&x| {
            let column = (0..height).filter(|&y| mask[y as usize * width as usize + x as usize]);
            column.count() >= least
        })
        .collect();
    Some(Content {
        low: Vec2::new(*columns.first()? as f32, *rows.first()? as f32),
        high: Vec2::new(*columns.last()? as f32 + 1.0, *rows.last()? as f32 + 1.0),
    })
}

impl Reference {
    /// Hangs a picture up for a viewer that is turned by `turn`. Two anchors fix its size and
    /// place; without them, what it shows is fitted to the height of `around`.
    pub fn new(
        name: impl Into<String>,
        bytes: Arc<[u8]>,
        turn: Quat,
        anchors: Option<[Anchor; 2]>,
        around: Bounds,
    ) -> Result<Reference, crate::Error> {
        let image = rikka_image::read(&bytes[..]).decode()?;
        let (width, height) = image.dimensions();
        let size = Vec2::new(width as f32, height as f32);
        let (right, up) = (turn * Vec3::X, turn * Vec3::Y);
        let flat = |at: Vec3| Vec2::new(at.dot(right), at.dot(up));
        let middle = around.center();
        let anchors = match anchors {
            Some(anchors) => anchors,
            None => {
                let content = bounds_of(&image).unwrap_or(Content {
                    low: Vec2::ZERO,
                    high: size,
                });
                let across = (content.low.x + content.high.x) * 0.5;
                let heights = around.corners().map(|corner| flat(corner).y);
                let (low, high) = heights
                    .into_iter()
                    .fold((f32::MAX, f32::MIN), |(low, high), y| {
                        (low.min(y), high.max(y))
                    });
                let spot = |y: f32| middle + up * (y - flat(middle).y);
                [
                    Anchor {
                        pixel: Vec2::new(across, content.low.y),
                        at: spot(high),
                    },
                    Anchor {
                        pixel: Vec2::new(across, content.high.y),
                        at: spot(low),
                    },
                ]
            }
        };
        let [first, second] = anchors;
        let pixels = second.pixel.distance(first.pixel);
        let metres = flat(second.at).distance(flat(first.at));
        if pixels < 1.0 || metres < 1e-5 {
            return Err(crate::Error::Placement(
                "the two anchors have to lie apart, in the picture and as seen from its side",
            ));
        }
        let scale = metres / pixels;
        let shift = (size * 0.5 - first.pixel) * scale;
        let depth = (middle - first.at).dot(turn * Vec3::Z);
        let center = first.at + right * shift.x - up * shift.y + turn * Vec3::Z * depth;
        Ok(Reference {
            name: name.into(),
            bytes,
            size: [width, height],
            view: PaintView {
                center,
                turn,
                width: size.x * scale,
                height: size.y * scale,
                distance: None,
            },
        })
    }
}
