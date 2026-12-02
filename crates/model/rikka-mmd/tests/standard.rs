use std::sync::Arc;

use rikka_mmd::{Pmx, standard_skeleton};
use rikka_model_core::Instance;

use crate::support::place;

const ARM_REST_DEGREES: f32 = 40.0;

#[test]
fn standard_skeleton_stands_in_mmd_rest_pose() {
    let model = standard_skeleton();
    let pmx = model.extensions.get::<Pmx>().expect("a PMX skeleton");
    assert!(pmx.bones.iter().any(|bone| bone.ik.is_some()));
    let instance = Instance::new(Arc::new(model.clone()));
    let arm = place(&model, &instance, "左ひじ") - place(&model, &instance, "左腕");
    let below = (-arm.y).atan2(arm.x).to_degrees();
    assert!((below - ARM_REST_DEGREES).abs() < 0.01, "{below}");
    assert!(
        place(&model, &instance, "左腕").x > 0.0,
        "the left arm is on +X"
    );
    let toe = place(&model, &instance, "左つま先");
    assert!(toe.y.abs() < 1e-5, "{toe}");
    assert!(
        toe.z > place(&model, &instance, "左足首").z,
        "the feet point to +Z"
    );
}
