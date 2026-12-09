use crate::support::{Boxes, Sheet};
use glam::Vec3;
use rikka_physics_cloth::{Cloth, Inputs};
use rikka_physics_tailor::PieceKind;

const HALF: f32 = 0.06;
const HEIGHT: f32 = -0.12;
const OPEN: f32 = 0.05;
const SQUEEZED: f32 = 0.003;
const CLOSING: u32 = 60;
const PATIENCE: u32 = 360;
const RESTING_SPEED: f32 = 0.005;
const SINKING: f32 = 0.004;

fn centres(frame: u32) -> [Vec3; 2] {
    let closed = (frame as f32 / CLOSING as f32).min(1.0);
    let gap = OPEN + (SQUEEZED - OPEN) * closed;
    [-1.0, 1.0].map(|side| Vec3::new(0.0, HEIGHT, side * (HALF + gap)))
}

#[test]
fn sheet_pinched_between_boxes_comes_to_rest() {
    let sheet = Sheet::new(10, 12, 0.02, PieceKind::Sheet);
    let boxes = Boxes::new(2, HALF);
    let mut cloth = crate::support::cloth(Cloth::builder());
    let rate = cloth.rate();
    let hanging = cloth
        .add_styled_figure(sheet.asset.clone(), [crate::support::style()])
        .expect("the sheet");
    let pinching = cloth.add_figure(boxes.asset.clone()).expect("the boxes");
    let still = sheet.instance();
    let mut before = crate::support::positions(&mut cloth, hanging);
    let mut speeds = Vec::new();
    let mut deepest = f32::MIN;
    let mut asleep = None;
    for frame in 0..CLOSING + PATIENCE {
        let centres = centres(frame);
        let placed = boxes.placed(&centres);
        let inputs = Inputs::new()
            .figure(hanging, &still)
            .figure(pinching, &placed);
        cloth
            .advance(f64::from(frame) / f64::from(rate), &inputs)
            .expect("a step");
        let after = crate::support::positions(&mut cloth, hanging);
        assert!(after.iter().all(|at| at.is_finite()), "frame {frame}");
        for position in &after {
            for centre in centres {
                deepest = deepest.max(boxes.depth_inside(*position, centre));
            }
        }
        speeds.push(crate::support::fastest(&before, &after, rate));
        if frame + 1 == CLOSING + PATIENCE {
            let fastest_particle = (0..after.len())
                .max_by(|&a, &b| {
                    let moved = |at: usize| before[at].distance(after[at]);
                    moved(a).total_cmp(&moved(b))
                })
                .unwrap_or_default();
            println!(
                "last frame: particle {fastest_particle} (row {}, column {}) moved from {} to {}",
                fastest_particle as u32 / sheet.columns,
                fastest_particle as u32 % sheet.columns,
                before[fastest_particle],
                after[fastest_particle]
            );
        }
        before = after;
        if frame > CLOSING && cloth.motion() == 0.0 {
            asleep = Some(frame);
            break;
        }
    }
    let held = &speeds[CLOSING as usize..];
    let sampled: Vec<String> = held
        .iter()
        .step_by(20)
        .map(|speed| format!("{:.1}", speed * 1000.0))
        .collect();
    let calm_from = held
        .iter()
        .rposition(|speed| *speed >= RESTING_SPEED)
        .map_or(0, |last| last + 1);
    println!(
        "pinched: mm/s every 20 frames after closing [{}], calm from frame {}, asleep at {asleep:?}, \
         at worst {:.1} mm inside a box",
        sampled.join(" "),
        CLOSING as usize + calm_from,
        deepest * 1000.0
    );
    assert!(
        calm_from < held.len(),
        "the pinched sheet still moves at {:.1} mm/s after {} frames",
        held.last().copied().unwrap_or_default() * 1000.0,
        held.len()
    );
    assert!(
        asleep.is_some(),
        "the pinched sheet never fell asleep within {PATIENCE} frames"
    );
    assert!(
        deepest < SINKING,
        "a particle sank {:.1} mm into a box",
        deepest * 1000.0
    );
}
