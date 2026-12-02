use paint_assistant::{Change, LayerRef, MaskShape, Order, Request, order};
use rikka_image_edit::{FillRule, Operation};
use serde_json::json;

fn change(order: Result<Order, String>) -> (String, Change) {
    match order.expect("an order").request {
        Request::Change { name, change } => (name, change),
        other => panic!("a change, not {other:?}"),
    }
}

#[test]
fn adjust_steps_parse_operation_layer_mask() {
    let (name, change) = change(order(
        "adjust",
        json!({
            "name": "空を暖かく",
            "steps": [
                { "op": "white_balance", "temperature": 5200, "layer": "Sky",
                  "mask": { "ellipse": [10, 10, 100, 50], "feather": 20, "invert": true } },
                { "op": "curves", "rgb": [[0, 0], [0.5, 0.55], [1, 1]], "layer": 2,
                  "mask": { "path": "M0 0 H10 V10 Z", "fill_rule": "evenodd" } },
                { "op": "auto_levels" }
            ]
        }),
    ));
    assert_eq!(name, "空を暖かく");
    let Change::Adjust(steps) = change else {
        panic!("an adjustment");
    };
    assert!(matches!(
        steps[0].recipe.steps()[0].operation(),
        Operation::WhiteBalance(_)
    ));
    assert!(matches!(
        steps[2].recipe.steps()[0].operation(),
        Operation::AutoLevels(_)
    ));
    assert_eq!(steps[0].layer, Some(LayerRef::Name("Sky".into())));
    assert_eq!(steps[1].layer, Some(LayerRef::Index(2)));
    let mask = steps[0].mask.as_ref().expect("a mask");
    assert_eq!(mask.shape, MaskShape::Ellipse([10.0, 10.0, 100.0, 50.0]));
    assert!(mask.invert && mask.feather == 20.0);
    assert!(matches!(
        steps[1].mask.as_ref().map(|mask| &mask.shape),
        Some(MaskShape::Path(_, FillRule::EvenOdd))
    ));

    let refused = order(
        "adjust",
        json!({ "name": "x", "steps": [{ "op": "levels" }, { "op": "blurr" }] }),
    )
    .expect_err("no such op");
    assert!(refused.starts_with("step 2 (blurr):"), "{refused}");
    for (step, says) in [
        (
            json!({ "op": "gaussian_blur", "radius": 5000 }),
            "outside 0.1…1000 px",
        ),
        (
            json!({ "op": "gaussian_blur", "sigma": 3 }),
            "`sigma` is no parameter",
        ),
        (
            json!({ "op": "levels", "rgb": { "blak": 3 } }),
            "`rgb.blak` is no parameter",
        ),
        (json!({ "op": "color_lookup" }), "needs `table`"),
        (
            json!({ "op": "invert", "amount": 1 }),
            "takes no parameters",
        ),
    ] {
        let refused =
            order("adjust", json!({ "name": "x", "steps": [step] })).expect_err("a refused step");
        assert!(refused.contains(says), "{refused}");
    }
    let unnamed = order(
        "adjust",
        json!({ "name": " ", "steps": [{ "op": "invert" }] }),
    )
    .expect_err("unnamed");
    assert!(unnamed.contains("name"), "{unnamed}");
    let layer = order(
        "adjust",
        json!({ "name": "x", "steps": [{ "op": "invert", "layer": -1 }] }),
    )
    .expect_err("no such layer reference");
    assert!(layer.contains("index or exact name"), "{layer}");
}
