use crate::support::{Boxes, Sheet, Surface};
use glam::Vec3;
use rikka_physics_cloth::{Cloth, Inputs};
use rikka_physics_tailor::{PieceKind, Quality, Style};

const COLUMNS: u32 = 14;
const ROWS: u32 = 18;
const SPACING: f32 = 0.02;
const HALF: f32 = 0.03;
const HEIGHT: f32 = -0.2;
const SWING: f32 = 0.22;
const STROKES: u32 = 6;
const STROKE: u32 = 12;
const REST: u32 = 60;
const CAUGHT_UP: f32 = 0.001;

fn strike(frame: u32) -> Vec3 {
    let along = (frame as f32 / STROKE as f32).min(STROKES as f32);
    let sideways = 0.05 * (0.5 * along).sin();
    Vec3::new(
        sideways,
        HEIGHT,
        SWING * (std::f32::consts::PI * along).cos(),
    )
}

fn behind(boxes: &Boxes, held: &[Vec3], centre: Vec3) -> f32 {
    held.iter()
        .zip(&boxes.asset.body.vertices)
        .map(|(held, vertex)| held.distance(vertex.rest + centre))
        .fold(0.0, f32::max)
}

fn struck(quality: Quality) {
    let sheet = Sheet::new(COLUMNS, ROWS, SPACING, PieceKind::Sheet);
    let boxes = Boxes::new(1, HALF);
    let mut cloth = crate::support::cloth(Cloth::builder().quality(quality));
    let style = Style {
        self_collision: true,
        thickness: 0.003,
        ..crate::support::style()
    };
    let hanging = cloth
        .add_styled_figure(sheet.asset.clone(), [style])
        .expect("the sheet");
    let fist = cloth.add_figure(boxes.asset.clone()).expect("the box");
    let still = sheet.instance();
    let triangles = &sheet.asset.pieces[0].triangles;
    let mut lifted = 0.0f32;
    for frame in 0..STROKES * STROKE + REST {
        let centre = strike(frame);
        let placed = boxes.placed(&[centre]);
        let inputs = Inputs::new().figure(hanging, &still).figure(fist, &placed);
        cloth
            .advance(f64::from(frame) / f64::from(cloth.rate()), &inputs)
            .expect("a step");
        let points = crate::support::positions(&mut cloth, hanging);
        assert!(points.iter().all(|at| at.is_finite()), "frame {frame}");
        lifted = points.iter().map(|at| at.z.abs()).fold(lifted, f32::max);
        let drawn = Surface {
            points: &points,
            triangles,
        };
        let held = cloth.read_body(fist).expect("the collision body");
        let body = Surface {
            points: &held,
            triangles: &boxes.asset.body.triangles,
        };
        let behind = behind(&boxes, &held, centre);
        println!(
            "{quality:?} frame {frame}: {:.1} mm behind",
            behind * 1000.0
        );
        assert_eq!(
            drawn.crossings_with(&body),
            0,
            "{quality:?}: the sheet crosses the box at frame {frame}"
        );
        assert_eq!(
            drawn.crossings_with_itself(),
            0,
            "{quality:?}: the sheet crosses itself at frame {frame}"
        );
    }
    assert!(lifted > SWING * 0.5, "the box never moved the sheet");
    let wanted = strike(STROKES * STROKE + REST);
    let held = cloth.read_body(fist).expect("the collision body");
    let behind = behind(&boxes, &held, wanted);
    assert!(
        behind < CAUGHT_UP,
        "{quality:?}: the box still trails its pose by {:.1} mm",
        behind * 1000.0
    );
}

#[test]
fn box_striking_through_sheet_never_crosses_it() {
    for quality in [Quality::Low, Quality::Medium, Quality::High] {
        struck(quality);
    }
}
