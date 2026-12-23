use animator_garment::{Grip, hold, pins};
use rikka_model_core::PartSlot;

use crate::support::standing_sheet;

#[test]
fn hanging_grip_takes_the_top_band_within_its_width() {
    let sheet = standing_sheet();
    let positions = &sheet.meshes[0].vertices.positions;
    let grip = Grip {
        width: 0.36,
        depth: 0.04,
    };
    let pinned = pins(&sheet, grip);
    let columns_within = positions
        .iter()
        .filter(|at| at.y > 0.49 && at.x.abs() <= 0.18 + 1e-6)
        .count();
    assert_eq!(
        pinned.len(),
        columns_within,
        "one pin per column of the top row"
    );
    for key in &pinned {
        let at = positions[key.vertex as usize];
        assert!(
            at.y > 0.49 && at.x.abs() <= 0.18 + 1e-6,
            "{at} is no shoulder"
        );
    }
    let held = hold(&sheet, &pinned).expect("a hold");
    assert!((held.top - 0.5).abs() < 1e-5);
    assert!(held.centre.x.abs() < 1e-5);
}

#[test]
fn waist_grips_span_the_garment_and_shoulders_stay_narrow() {
    let sheet = standing_sheet();
    let waist = pins(&sheet, Grip::for_slot(PartSlot::Bottom));
    let shoulders = pins(&sheet, Grip::for_slot(PartSlot::Top));
    assert_eq!(waist.len(), 13, "the whole top row");
    assert!(shoulders.len() < waist.len());
    assert!(Grip::for_slot(PartSlot::Top).validate().is_ok());
    assert!(
        Grip {
            width: 0.0,
            depth: 0.04
        }
        .validate()
        .is_err()
    );
}
