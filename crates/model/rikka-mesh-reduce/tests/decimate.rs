use rikka_mesh_edit::SelectMode;
use rikka_mesh_reduce::{Collapse, DecimateOptions, Error, decimate, decimate_collapse};

use crate::support::{Mesh, Outcome, assert_mesh, assert_outcome, edit_mesh, oracle, selected};

#[test]
fn decimate_matches_blender() {
    let sphere: Mesh = oracle("decimate", "SPHERE");
    let mut mesh = selected(&sphere, SelectMode::VERT);
    decimate(
        &mut mesh,
        &DecimateOptions {
            ratio: 0.5,
            ..DecimateOptions::default()
        },
    )
    .expect("valid options");
    assert_outcome(&mesh, &oracle::<Outcome>("decimate", "SPHERE_HALF"));
}

#[test]
fn decimate_collapse_matches_blender() {
    let sphere: Mesh = oracle("decimate", "SPHERE");
    let mut mesh = edit_mesh(&sphere, SelectMode::VERT);
    decimate_collapse(
        &mut mesh,
        &Collapse {
            factor: 0.4,
            ..Collapse::default()
        },
    );
    assert_mesh(&mesh, &oracle::<Mesh>("decimate", "MODIFIER_COLLAPSE"));
}

#[test]
fn decimate_rejects_ratio_above_one() {
    let sphere: Mesh = oracle("decimate", "SPHERE");
    let mut mesh = selected(&sphere, SelectMode::VERT);
    let result = decimate(
        &mut mesh,
        &DecimateOptions {
            ratio: 1.5,
            ..DecimateOptions::default()
        },
    );
    assert!(matches!(result, Err(Error::OutOfRange("ratio"))));
}
