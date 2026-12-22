use paint_assistant::{
    Change, DrawStep, Drawing, EditOrder, LayerRef, LayerStep, MaskShape, ObjectChange, ObjectRef,
    ObjectStep, Request, order,
};
use rikka_figure::{Form, Shape};
use rikka_image_edit::Operation;
use rikka_types::Point;
use serde_json::{Value, json};

fn edit(steps: Value) -> Result<EditOrder, String> {
    match order("edit", json!({ "name": "空を暖かく", "steps": steps }))?.request {
        Request::Edit(edit) => Ok(edit),
        other => panic!("an edit, not {other:?}"),
    }
}

fn changes(steps: Value) -> Vec<Change> {
    edit(steps)
        .expect("an edit")
        .steps
        .into_iter()
        .map(|step| step.change)
        .collect()
}

#[test]
fn one_edit_mixes_layers_drawing_and_effects() {
    let changes = changes(json!([
        { "op": "layer.new", "name": "Button" },
        { "op": "draw.rectangle", "rect": [10, 20, 30, 40], "radius": 8, "fill": "#ff0000", "as": "box" },
        { "op": "object.move", "objects": ["box", 3], "offset": [5, 0] },
        { "op": "adjust", "effect": "white_balance", "params": { "temperature": 5200 }, "layer": "Sky",
          "mask": { "ellipse": [10, 10, 100, 50], "feather": 20, "invert": true } },
        { "op": "layer.transform", "scale": 50, "move": [0, -10] },
    ]));
    assert!(matches!(&changes[0], Change::Layer(LayerStep::New { name, .. }) if name == "Button"));
    let Change::Draw(DrawStep {
        label,
        drawing: Drawing::Object(Form::Shape { shape, look, .. }),
        ..
    }) = &changes[1]
    else {
        panic!("a rectangle object");
    };
    assert_eq!(label.as_deref(), Some("box"));
    assert_eq!(*shape, Shape::Rectangle { radius: 8.0 });
    assert!(look.fill.is_some() && look.outline.is_none());
    let Change::Object(ObjectStep::Move { objects, .. }) = &changes[2] else {
        panic!("a moved object");
    };
    assert_eq!(
        *objects,
        [ObjectRef::Label("box".to_owned()), ObjectRef::Id(3)]
    );
    let Change::Adjust(adjust) = &changes[3] else {
        panic!("an adjustment");
    };
    assert!(matches!(
        adjust.recipe.steps()[0].operation(),
        Operation::WhiteBalance(_)
    ));
    assert_eq!(adjust.layer, Some(LayerRef::Name("Sky".to_owned())));
    let mask = adjust.mask.as_ref().expect("a mask");
    assert_eq!(mask.shape, MaskShape::Ellipse([10.0, 10.0, 100.0, 50.0]));
    assert!(mask.invert && mask.feather == 20.0);
    let Change::Layer(LayerStep::Transform { transform, .. }) = &changes[4] else {
        panic!("a transform");
    };
    let moved = transform
        .map(Point::new(10.0, 10.0))
        .apply(Point::new(20.0, 10.0));
    assert_eq!((moved.x, moved.y), (15.0, 0.0));
}

#[test]
fn refusals_name_every_wrong_step() {
    let refused = edit(json!([
        { "op": "adjust", "effect": "blurr" },
        { "op": "adjust", "effect": "gaussian_blur", "params": { "radius": 5000 } },
        { "op": "adjust", "effect": "gaussian_blur", "params": { "sigma": 3 } },
        { "op": "draw.rectangle", "rect": [0, 0, 5, 5] },
        { "op": "draw.text", "text": "Hi", "color": "#000000", "size": 12 },
        { "op": "layer.set" },
        { "op": "layer.place", "path": "/nowhere/at/all.png" },
        { "op": "object.move", "objects": [], "offset": [1, 1] },
    ]))
    .expect_err("nothing fits");
    for says in [
        "step 1 (adjust): there is no effect \"blurr\"",
        "outside 0.1…1000 px",
        "`sigma` is no parameter",
        "step 4 (draw.rectangle): give `fill`, `stroke` or both",
        "place the text `at` a point or `inside`",
        "step 6 (layer.set): give `name`, `visible`, `opacity` or `blend`",
        "there is no file at /nowhere/at/all.png",
        "step 8 (object.move): `objects`",
    ] {
        assert!(refused.contains(says), "{says}: {refused}");
    }
    assert!(
        order(
            "edit",
            json!({ "name": " ", "steps": [{ "op": "select.all" }] })
        )
        .is_err()
    );
}

#[test]
fn an_object_change_keeps_what_it_leaves_out() {
    let steps = changes(json!([
        { "op": "draw.ellipse", "rect": [0, 0, 10, 20], "fill": "#00ff00", "stroke": "#000000" },
        { "op": "object.set", "object": 1, "fill": "none", "width": 9 },
        { "op": "object.set", "object": 1, "text": "Hi" },
    ]));
    let Change::Draw(DrawStep {
        drawing: Drawing::Object(form),
        ..
    }) = &steps[0]
    else {
        panic!("an ellipse");
    };
    let change = |at: usize| -> &ObjectChange {
        match &steps[at] {
            Change::Object(ObjectStep::Set { change, .. }) => change,
            other => panic!("a change, not {other:?}"),
        }
    };
    let Ok(Form::Shape { frame, look, .. }) = change(1).drawn(form) else {
        panic!("a changed ellipse");
    };
    assert_eq!((frame.width, frame.height), (10.0, 20.0));
    assert!(look.fill.is_none());
    assert_eq!(look.outline.map(|pen| pen.width), Some(9.0));
    assert_eq!(
        change(2).drawn(form),
        Err("a shape has no `text`".to_owned())
    );
}
