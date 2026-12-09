use crate::support::Sheet;
use glam::{Mat4, Vec3};
use rikka_physics_cloth::Cloth;
use rikka_physics_tailor::{PieceKind, Style};

fn crossing(p: Vec3, q: Vec3, [a, b, c]: [Vec3; 3]) -> bool {
    let n = (b - a).cross(c - a);
    let (dp, dq) = ((p - a).dot(n), (q - a).dot(n));
    if dp * dq >= 0.0 {
        return false;
    }
    let hit = p + (q - p) * (dp / (dp - dq));
    [(a, b), (b, c), (c, a)]
        .iter()
        .all(|(from, to)| (*to - *from).cross(hit - *from).dot(n) > 0.0)
}

const SPACING: f32 = 0.02;
const ADJOINING: f32 = 1.5;
const THICKNESS: f32 = 0.004;
const FLOOR_GAP: f32 = 0.005;
const FRICTION: f32 = 0.6;
const LAID: u32 = 150;
const FOLDED: u32 = 180;
const SETTLED: u32 = 90;

#[test]
fn folded_sheet_layers_do_not_cross() {
    let sheet = Sheet::new(14, 20, SPACING, PieceKind::Sheet);
    let mut cloth = crate::support::cloth(Cloth::builder().floor(0.0));
    let style = Style {
        self_collision: true,
        thickness: THICKNESS,
        friction: FRICTION,
        damping: rikka_physics_tailor::Curve::flat(0.05),
        ..crate::support::style()
    };
    let figure = cloth
        .add_styled_figure(sheet.asset.clone(), [style])
        .expect("a figure");
    let mut instance = sheet.instance();
    for frame in 0..LAID + FOLDED + SETTLED {
        let laid = (frame as f32 / LAID as f32).min(1.0);
        let folded = (frame.saturating_sub(LAID) as f32 / FOLDED as f32).min(1.0);
        let height = 0.42 - 0.40 * laid + 0.02 * (4.0 * folded).min(1.0);
        let along = 0.40 * laid - 0.30 * folded;
        instance.set_transform(Mat4::from_translation(Vec3::new(0.0, height, along)));
        crate::support::step(&mut cloth, figure, &instance, frame);
    }
    let positions = crate::support::positions(&mut cloth, figure);
    assert!(positions.iter().all(|p| p.is_finite()));
    let piece = &sheet.asset.pieces[0];
    let lowest = positions.iter().map(|p| p.y).fold(f32::MAX, f32::min);
    assert!(
        lowest > -0.001,
        "the sheet sank {lowest} m through the floor"
    );
    let rest = sheet.rest();
    let mut crossings = 0;
    for edge in &piece.edges {
        let [i, j] = edge.ends;
        for triangle in &piece.triangles {
            let adjoining = triangle.iter().any(|&corner| {
                [i, j].iter().any(|&end| {
                    rest[corner as usize].distance(rest[end as usize]) < ADJOINING * SPACING
                })
            });
            if adjoining {
                continue;
            }
            let corners = triangle.map(|corner| positions[corner as usize]);
            if crossing(positions[i as usize], positions[j as usize], corners) {
                crossings += 1;
            }
        }
    }
    let stacked = positions
        .iter()
        .filter(|p| p.y > FLOOR_GAP + 0.5 * THICKNESS && p.y < 0.03)
        .count();
    let highest = positions.iter().map(|p| p.y).fold(f32::MIN, f32::max);
    let longest = piece
        .edges
        .iter()
        .map(|edge| {
            let [i, j] = edge.ends.map(|end| positions[end as usize]);
            i.distance(j) / edge.rest
        })
        .fold(f32::MIN, f32::max);
    let mut heights: Vec<f32> = positions.iter().map(|p| p.y).collect();
    heights.sort_by(f32::total_cmp);
    let quartiles: Vec<String> = [0, 1, 2, 3, 4]
        .map(|quarter| format!("{:.4}", heights[(heights.len() - 1) * quarter / 4]))
        .to_vec();
    println!(
        "{stacked} of {} particles lie on the sheet itself, {crossings} edges cross the sheet; heights {lowest:.4}..{highest:.4} m (quartiles {}), longest edge {:.2}x rest",
        positions.len(),
        quartiles.join(" "),
        longest
    );
    assert!(
        stacked > 3 * sheet.columns as usize,
        "the sheet did not fold over itself"
    );
    assert_eq!(crossings, 0);
}
