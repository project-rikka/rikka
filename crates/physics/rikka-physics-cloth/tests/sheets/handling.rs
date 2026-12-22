use std::sync::Arc;

use crate::support::{Boxes, Sheet, Surface};
use glam::Vec3;
use rikka_physics_cloth::{Cloth, Inputs};
use rikka_physics_tailor::{
    Arm, Body, ClothAsset, Fastening, Limb, Piece, PieceKind, Style, Touch,
};

const COLUMNS: u32 = 12;
const ROWS: u32 = 14;
const SPACING: f32 = 0.02;

#[test]
fn loosened_sheet_falls_and_is_sewn_on_again() {
    const FLOOR: f32 = -0.6;
    const WORN: u32 = 30;
    const LOOSE: u32 = 120;
    const SEWING: u32 = 120;
    const SETTLED: u32 = 60;
    let sheet = Sheet::new(COLUMNS, ROWS, SPACING, PieceKind::Sheet);
    let mut cloth = crate::support::cloth(Cloth::builder().floor(FLOOR));
    let figure = cloth
        .add_styled_figure(sheet.asset.clone(), [crate::support::style()])
        .expect("a figure");
    let instance = sheet.instance();
    let piece = sheet.asset.pieces[0].key;
    let rest = sheet.rest();
    let seam = |points: &[Vec3]| {
        sheet.asset.pieces[0]
            .particles
            .iter()
            .zip(points)
            .zip(&rest)
            .filter(|((particle, _), _)| particle.pinned)
            .map(|((_, now), rest)| now.distance(*rest))
            .fold((f32::MAX, 0.0f32), |(least, most), apart| {
                (least.min(apart), most.max(apart))
            })
    };
    for frame in 0..WORN + LOOSE + SEWING + SETTLED {
        let hold = match frame {
            0..WORN => 1.0,
            frame if frame < WORN + LOOSE => 0.0,
            frame => ((frame - WORN - LOOSE) as f32 / SEWING as f32).min(1.0),
        };
        let inputs = Inputs::new()
            .figure(figure, &instance)
            .fasten(figure, Fastening { piece, hold });
        cloth
            .advance(f64::from(frame) / f64::from(cloth.rate()), &inputs)
            .expect("a step");
        if frame + 1 == WORN {
            let (_, most) = seam(&crate::support::positions(&mut cloth, figure));
            assert!(most < 1.0e-4, "the worn seam strayed {most} m");
        }
        if frame + 1 == WORN + LOOSE {
            let (least, _) = seam(&crate::support::positions(&mut cloth, figure));
            assert!(least > 0.2, "the loosened seam fell only {least} m");
        }
    }
    let (_, most) = seam(&crate::support::positions(&mut cloth, figure));
    assert!(most < 1.0e-3, "the seam came back within {most} m only");
}

#[test]
fn sewing_on_again_never_crosses_what_lies_between() {
    const FLOOR: f32 = -0.6;
    const HALF: f32 = 0.08;
    const FALLING: u32 = 90;
    const SLIDING: u32 = 40;
    const SEWING: u32 = 120;
    let sheet = Sheet::new(COLUMNS, ROWS, SPACING, PieceKind::Sheet);
    let boxes = Boxes::new(1, HALF);
    let mut cloth = crate::support::cloth(Cloth::builder().floor(FLOOR));
    let falling = cloth
        .add_styled_figure(sheet.asset.clone(), [crate::support::style()])
        .expect("the sheet");
    let between = cloth.add_figure(boxes.asset.clone()).expect("the box");
    let still = sheet.instance();
    let piece = sheet.asset.pieces[0].key;
    for frame in 0..FALLING + SLIDING + SEWING {
        let slid = (frame.saturating_sub(FALLING) as f32 / SLIDING as f32).min(1.0);
        let placed = boxes.placed(&[Vec3::new(0.0, -0.3, 0.5 * (1.0 - slid))]);
        let hold = frame.saturating_sub(FALLING + SLIDING) as f32 / SEWING as f32;
        let inputs = Inputs::new()
            .figure(falling, &still)
            .figure(between, &placed)
            .fasten(falling, Fastening { piece, hold });
        cloth
            .advance(f64::from(frame) / f64::from(cloth.rate()), &inputs)
            .expect("a step");
        let points = crate::support::positions(&mut cloth, falling);
        let held = cloth.read_body(between).expect("the collision body");
        let crossings = Surface {
            points: &points,
            triangles: &sheet.asset.pieces[0].triangles,
        }
        .crossings_with(&Surface {
            points: &held,
            triangles: &boxes.asset.body.triangles,
        });
        assert_eq!(crossings, 0, "the sheet crosses the box at frame {frame}");
    }
}

struct Worn {
    boxes: Boxes,
    asset: Arc<ClothAsset>,
}

impl Worn {
    fn beside_arm(half: f32) -> Worn {
        let sheet = Sheet::new(COLUMNS, ROWS, SPACING, PieceKind::Sheet);
        let boxes = Boxes::new(2, half);
        let whole = &boxes.asset.body;
        let body = Body {
            vertices: whole.vertices[8..].to_vec(),
            triangles: whole.triangles[12..]
                .iter()
                .map(|corners| corners.map(|corner| corner - 8))
                .collect(),
            ..Body::default()
        };
        let piece = Piece {
            outside: vec![Limb::LeftArm],
            bindings: Vec::new(),
            ..sheet.asset.pieces[0].clone()
        };
        let asset = Arc::new(ClothAsset {
            rest_worlds: boxes.asset.rest_worlds.clone(),
            limbs: vec![None, Some(Limb::LeftArm)],
            pieces: vec![piece],
            body,
        });
        Worn { boxes, asset }
    }

    fn stroke(&self, grip: f32, from: f32, to: f32) -> (f32, f32) {
        const HUNG: u32 = 20;
        const STROKE: u32 = 40;
        let mut cloth = crate::support::cloth(Cloth::builder());
        let figure = cloth.add_figure(Arc::clone(&self.asset)).expect("a figure");
        let (mut least, mut most) = (0.0f32, 0.0f32);
        for frame in 0..HUNG + STROKE {
            let share = frame.saturating_sub(HUNG) as f32 / STROKE as f32;
            let arm = Vec3::new(0.0, -0.18, from + (to - from) * share);
            let placed = self.boxes.placed(&[Vec3::ZERO, arm]);
            let inputs = Inputs::new().figure(figure, &placed).touch(
                figure,
                Touch {
                    arm: Arm::Left,
                    grip,
                },
            );
            cloth
                .advance(f64::from(frame) / f64::from(cloth.rate()), &inputs)
                .expect("a step");
            for at in crate::support::positions(&mut cloth, figure) {
                least = least.min(at.z);
                most = most.max(at.z);
            }
        }
        (least, most)
    }
}

#[test]
fn only_chosen_arm_carries_cloth_off_from_within() {
    let worn = Worn::beside_arm(0.03);
    let (_, left) = worn.stroke(0.0, -0.12, 0.12);
    let (_, carried) = worn.stroke(1.0, -0.12, 0.12);
    let (pressed, _) = worn.stroke(0.0, 0.12, -0.05);
    println!("left {left:.3} m, carried {carried:.3} m, pressed {pressed:.3} m");
    assert!(
        left < 0.04,
        "an arm left alone carried the sheet {left} m off"
    );
    assert!(
        carried > 0.08,
        "the chosen arm carried the sheet only {carried} m"
    );
    assert!(
        pressed < -0.06,
        "an arm from outside pressed the sheet only to {pressed} m"
    );
}

const DRAG: f32 = 0.06;

fn slipped(grip: f32) -> f32 {
    const HALF: f32 = 0.04;
    const HEIGHT: f32 = -0.16;
    const PRESSING: u32 = 40;
    const DRAGGING: u32 = 60;
    let sheet = Sheet::new(COLUMNS, ROWS, SPACING, PieceKind::Sheet);
    let boxes = Boxes::new(1, HALF);
    let hand = Arc::new(ClothAsset {
        limbs: vec![Some(Limb::LeftArm)],
        ..(*boxes.asset).clone()
    });
    let mut cloth = crate::support::cloth(Cloth::builder());
    let style = Style {
        friction: 0.2,
        ..crate::support::style()
    };
    let hanging = cloth
        .add_styled_figure(sheet.asset.clone(), [style])
        .expect("the sheet");
    let pressing = cloth.add_figure(Arc::clone(&hand)).expect("the hand");
    let still = sheet.instance();
    let mut before = Vec::new();
    for frame in 0..PRESSING + DRAGGING {
        let pressed = (frame as f32 / PRESSING as f32).min(1.0);
        let along = frame.saturating_sub(PRESSING) as f32 / DRAGGING as f32;
        let centre = Vec3::new(DRAG * along, HEIGHT, -0.12 + 0.088 * pressed);
        let placed = boxes.placed(&[centre]);
        let inputs = Inputs::new()
            .figure(hanging, &still)
            .figure(pressing, &placed)
            .touch(
                pressing,
                Touch {
                    arm: Arm::Left,
                    grip,
                },
            );
        cloth
            .advance(f64::from(frame) / f64::from(cloth.rate()), &inputs)
            .expect("a step");
        let points = crate::support::positions(&mut cloth, hanging);
        let held = cloth.read_body(pressing).expect("the hand's skin");
        let crossings = Surface {
            points: &points,
            triangles: &sheet.asset.pieces[0].triangles,
        }
        .crossings_with(&Surface {
            points: &held,
            triangles: &hand.body.triangles,
        });
        assert_eq!(crossings, 0, "grip {grip}: the hand crosses at {frame}");
        if frame + 1 == PRESSING {
            before = points;
        } else if frame + 1 == PRESSING + DRAGGING {
            let under_hand: Vec<f32> = before
                .iter()
                .zip(&points)
                .filter(|(then, _)| then.x.abs() < HALF && (then.y - HEIGHT).abs() < HALF)
                .map(|(then, now)| now.x - then.x)
                .collect();
            return DRAG - under_hand.iter().sum::<f32>() / under_hand.len() as f32;
        }
    }
    DRAG
}

#[test]
fn only_touching_arm_drags_cloth_along() {
    let loose = slipped(0.0);
    let gripped = slipped(1.0);
    println!("the hand slipped {loose:.4} m without and {gripped:.4} m with a grip");
    assert!(
        gripped < 0.75 * loose,
        "a gripping hand slips {gripped} m, a sliding one {loose} m"
    );
}
