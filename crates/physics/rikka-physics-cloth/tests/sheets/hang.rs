use std::f32::consts::TAU;
use std::sync::Arc;

use crate::support::Sheet;
use glam::{Mat4, Vec3};
use rikka_physics_cloth::Cloth;
use rikka_physics_tailor::{EdgeKind, PieceKind, Quality, Style};

const SETTLING: u32 = 240;
const STRETCH_TOLERANCE: f32 = 0.02;
const SWINGING: u32 = 60;
const SWING: f32 = 0.05;
const PATIENCE: u32 = 480;
const RESTING_SPEED: f32 = 0.005;
const ASLEEP_STEPS: u32 = 20;
const SLANT: f32 = 0.7;
const GRAVITY: f32 = 9.81;
const HELD: f32 = 0.001;

#[test]
fn hanging_sheet_keeps_structural_edges_near_rest_length() {
    let sheet = Sheet::new(10, 12, 0.02, PieceKind::Sheet);
    let piece = &sheet.asset.pieces[0];
    let mut failures = Vec::new();
    for quality in [Quality::Low, Quality::Medium, Quality::High] {
        let mut cloth = crate::support::cloth(Cloth::builder().quality(quality));
        let figure = cloth
            .add_styled_figure(sheet.asset.clone(), [crate::support::style()])
            .expect("a figure");
        let instance = sheet.instance();
        for frame in 0..SETTLING {
            crate::support::step(&mut cloth, figure, &instance, frame);
        }
        let positions = crate::support::positions(&mut cloth, figure);
        let ratios: Vec<([u32; 2], f32)> = piece
            .edges
            .iter()
            .filter(|edge| edge.kind == EdgeKind::Structural)
            .map(|edge| {
                let [a, b] = edge.ends.map(|end| positions[end as usize]);
                (edge.ends, a.distance(b) / edge.rest)
            })
            .collect();
        let extreme = |pick: fn(f32, f32) -> bool| {
            ratios
                .iter()
                .copied()
                .reduce(|best, next| if pick(next.1, best.1) { next } else { best })
                .expect("structural edges")
        };
        let (stretched, longest) = extreme(|next, best| next > best);
        let (squeezed, shortest) = extreme(|next, best| next < best);
        let cell = |ends: [u32; 2]| ends.map(|end| (end / sheet.columns, end % sheet.columns));
        let drop = positions.iter().map(|at| -at.y).fold(f32::MIN, f32::max);
        println!(
            "{quality:?}: structural edges between {:+.2}% (rows, columns {:?}) and {:+.2}% ({:?}) of rest, \
             lowest point {drop:.4} m down, motion {:.1} mm/s",
            (shortest - 1.0) * 100.0,
            cell(squeezed),
            (longest - 1.0) * 100.0,
            cell(stretched),
            cloth.motion() * 1000.0
        );
        if (longest - 1.0).max(1.0 - shortest) > STRETCH_TOLERANCE {
            failures.push(format!(
                "{quality:?} {:+.2}%..{:+.2}%",
                (shortest - 1.0) * 100.0,
                (longest - 1.0) * 100.0
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "structural edges left {}% of rest length: {failures:?}",
        STRETCH_TOLERANCE * 100.0
    );
}

#[test]
fn still_sheet_falls_asleep_and_stays_put() {
    let sheet = Sheet::new(10, 12, 0.02, PieceKind::Sheet);
    let mut cloth = crate::support::cloth(Cloth::builder());
    let figure = cloth
        .add_styled_figure(sheet.asset.clone(), [crate::support::style()])
        .expect("a figure");
    let mut instance = sheet.instance();
    let mut swinging_motion = 0.0f32;
    for frame in 0..SWINGING {
        let sway = SWING * (TAU * frame as f32 / SWINGING as f32).sin();
        instance.set_transform(Mat4::from_translation(Vec3::new(sway, 0.0, 0.0)));
        crate::support::step(&mut cloth, figure, &instance, frame);
        swinging_motion = swinging_motion.max(cloth.motion());
    }
    instance.set_transform(Mat4::IDENTITY);
    let mut calming = Vec::new();
    let asleep = (SWINGING..SWINGING + PATIENCE).find(|&frame| {
        crate::support::step(&mut cloth, figure, &instance, frame);
        if (frame - SWINGING) % 30 == 0 {
            calming.push(format!("{:.1}", cloth.motion() * 1000.0));
        }
        cloth.motion() == 0.0
    });
    println!(
        "swinging at up to {:.1} mm/s, then mm/s every 30 frames [{}], asleep {:?} frames after the pose stopped",
        swinging_motion * 1000.0,
        calming.join(" "),
        asleep.map(|frame| frame - SWINGING)
    );
    assert!(
        swinging_motion > RESTING_SPEED,
        "the swinging sheet reported only {swinging_motion} m/s"
    );
    let asleep = asleep.unwrap_or_else(|| {
        panic!(
            "the still sheet never fell asleep within {PATIENCE} frames (motion {} m/s)",
            cloth.motion()
        )
    });
    let sleeping = crate::support::bits(&mut cloth, figure);
    for frame in asleep + 1..=asleep + ASLEEP_STEPS {
        crate::support::step(&mut cloth, figure, &instance, frame);
        assert_eq!(cloth.motion(), 0.0, "frame {frame} woke up");
    }
    assert_eq!(
        crate::support::bits(&mut cloth, figure),
        sleeping,
        "the sleeping sheet moved"
    );
}

#[test]
fn supported_sheet_keeps_its_modelled_slant() {
    let sheet = Sheet::new(10, 12, 0.02, PieceKind::Sheet);
    let gravity = Vec3::new(0.0, -SLANT.cos(), -SLANT.sin()) * GRAVITY;
    let mut asset = (*sheet.asset).clone();
    for particle in &mut asset.pieces[0].particles {
        particle.support = Vec3::Z * SLANT.sin();
    }
    let asset = Arc::new(asset);
    let mut failures = Vec::new();
    for bend in [0.0, 0.4, 0.8] {
        let style = Style {
            support: 1.0,
            bend,
            ..crate::support::style()
        };
        let mut cloth = crate::support::cloth(Cloth::builder().gravity(gravity));
        let figure = cloth
            .add_styled_figure(Arc::clone(&asset), [style])
            .expect("a figure");
        let instance = sheet.instance();
        for frame in 0..SETTLING {
            crate::support::step(&mut cloth, figure, &instance, frame);
        }
        let farthest = crate::support::positions(&mut cloth, figure)
            .iter()
            .zip(sheet.rest())
            .map(|(at, rest)| at.distance(rest))
            .fold(0.0, f32::max);
        println!(
            "bend {bend}: the supported sheet rests {:.3} mm from its modelled shape",
            farthest * 1000.0
        );
        if farthest > HELD {
            failures.push(format!("bend {bend}: {:.3} mm", farthest * 1000.0));
        }
    }
    assert!(
        failures.is_empty(),
        "the supported sheet left its modelled shape: {failures:?}"
    );
}
