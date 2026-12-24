use glam::{Vec2, Vec3};
use modeler_project::Reference;
use rikka_contact_sheet::{Canvas, Corner};
use rikka_image::Image;

use crate::shot::Shot;
use crate::studio::Picture;
use crate::{Told, words};

const LABEL: f32 = 12.0;
const RULE: [u8; 3] = [255, 255, 255];
const LEAST_GAP: f32 = 44.0;
const STEPS: [f32; 11] = [
    0.001, 0.002, 0.005, 0.01, 0.02, 0.05, 0.1, 0.2, 0.5, 1.0, 2.0,
];

fn axis_of(direction: Vec3) -> Option<(usize, f32)> {
    (0..3).find_map(|axis| {
        let along = direction[axis];
        (along.abs() > 0.9995).then_some((axis, along.signum()))
    })
}

/// Rules lines at round coordinates of the model over a straight view, and answers their step.
/// Views at an angle only get the axes that lie flat in them.
pub fn rule(picture: &mut Picture, shot: &Shot, step: Option<f32>) -> Told<f32> {
    let step = step.unwrap_or_else(|| {
        STEPS
            .into_iter()
            .find(|step| step / shot.scale() >= LEAST_GAP)
            .unwrap_or(5.0)
    });
    let (width, height) = (picture.size.width, picture.size.height);
    let mut canvas = Canvas::new(&mut picture.rgba, width, height).map_err(words)?;
    let names = ["x", "y", "z"];
    let digits = if step < 0.01 { 3 } else { 2 };
    let across = axis_of(shot.turn * Vec3::X);
    let upwards = axis_of(shot.turn * Vec3::Y);
    let ends = [
        shot.place(Vec2::ZERO),
        shot.place(Vec2::new(width as f32, height as f32)),
    ];
    for (axis, is_across) in [(across, true), (upwards, false)] {
        let Some((axis, _)) = axis else {
            continue;
        };
        let (from, to) = (
            ends[0][axis].min(ends[1][axis]),
            ends[0][axis].max(ends[1][axis]),
        );
        let mut line = (from / step).ceil() as i64;
        while line as f32 * step <= to {
            let value = line as f32 * step;
            let mut at = shot.center;
            at[axis] = value;
            let pixel = shot.pixel(at);
            let alpha = if line == 0 { 0.75 } else { 0.28 };
            let name = format!("{} {value:.digits$}", names[axis]);
            match is_across {
                true => {
                    let x = pixel.x.round() as i64;
                    canvas.fill(x, 0, 1, i64::from(height), RULE, alpha);
                    canvas.label(
                        &name,
                        LABEL,
                        x + 2,
                        i64::from(height) - 2,
                        Corner::BottomLeft,
                    );
                }
                false => {
                    let y = pixel.y.round() as i64;
                    canvas.fill(0, y, i64::from(width), 1, RULE, alpha);
                    canvas.label(&name, LABEL, 2, y, Corner::BottomLeft);
                }
            }
            line += 1;
        }
    }
    Ok(step)
}

/// The part of a reference that a view shows, over the view itself or alone.
pub fn hang(
    picture: &mut Picture,
    shot: &Shot,
    reference: &Reference,
    image: &Image,
    opacity: f32,
) -> Told<()> {
    if !shot.faces(&reference.view) {
        return Err(format!(
            "the reference \"{}\" hangs in front of another side; look from there",
            reference.name
        ));
    }
    let (width, height) = image.dimensions();
    let pixels = image.rgba8();
    let view = &reference.view;
    let scale = Vec2::new(width as f32 / view.width, height as f32 / view.height);
    let turn = view.turn.inverse();
    for y in 0..picture.size.height {
        for x in 0..picture.size.width {
            let place = shot.place(Vec2::new(x as f32 + 0.5, y as f32 + 0.5));
            let flat = turn * (place - view.center);
            let u = width as f32 * 0.5 + flat.x * scale.x;
            let v = height as f32 * 0.5 - flat.y * scale.y;
            if u < 0.0 || v < 0.0 || u >= width as f32 || v >= height as f32 {
                continue;
            }
            let from = (v as usize * width as usize + u as usize) * 4;
            let to = (y as usize * picture.size.width as usize + x as usize) * 4;
            let share = f32::from(pixels[from + 3]) / 255.0 * opacity;
            for channel in 0..3 {
                let under = f32::from(picture.rgba[to + channel]);
                let over = f32::from(pixels[from + channel]);
                picture.rgba[to + channel] = (under + (over - under) * share).round() as u8;
            }
        }
    }
    Ok(())
}
