use crate::support::{Boxes, Sheet};
use glam::Vec3;
use rikka_physics_cloth::{Cloth, Inputs};
use rikka_physics_tailor::{PieceKind, Quality};

const HALF: f32 = 0.06;
const SINKING: f32 = 0.004;

#[test]
fn body_pushes_other_figures_cloth() {
    let sheet = Sheet::new(10, 10, 0.02, PieceKind::Sheet);
    let boxes = Boxes::new(1, HALF);
    let mut failures = Vec::new();
    for quality in [Quality::Low, Quality::Medium, Quality::High] {
        let mut cloth = crate::support::cloth(Cloth::builder().quality(quality));
        let hanging = cloth
            .add_styled_figure(sheet.asset.clone(), [crate::support::style()])
            .expect("the sheet");
        let pushing = cloth.add_figure(boxes.asset.clone()).expect("the box");
        let still = sheet.instance();
        let mut deepest = (f32::MIN, 0, 0);
        let mut farthest = 0.0f32;
        for frame in 0..150u32 {
            let travelled = (frame as f32 / 90.0).min(1.0);
            let centre = Vec3::new(0.0, -0.1, 0.25 - 0.5 * travelled);
            let inputs = Inputs::new()
                .figure(hanging, &still)
                .figure(pushing, &boxes.placed(&[centre]));
            cloth
                .advance(f64::from(frame) / 60.0, &inputs)
                .expect("a step");
            for (particle, position) in (0..).zip(crate::support::positions(&mut cloth, hanging)) {
                let inside = boxes.depth_inside(position, centre);
                if inside > deepest.0 {
                    deepest = (inside, frame, particle);
                }
                farthest = farthest.max(-position.z);
            }
        }
        let (inside, frame, particle) = deepest;
        println!(
            "{quality:?}: the sheet was pushed {farthest:.3} m back, at worst {:.1} mm inside the box \
             (frame {frame}, row {}, column {})",
            inside * 1000.0,
            particle / sheet.columns,
            particle % sheet.columns
        );
        if farthest <= 0.05 {
            failures.push(format!("{quality:?}: the box went through the sheet"));
        }
        if inside >= SINKING {
            failures.push(format!(
                "{quality:?}: a particle sank {:.1} mm into the box at frame {frame}",
                inside * 1000.0
            ));
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}
