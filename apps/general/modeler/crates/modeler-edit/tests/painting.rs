use rikka_rk3d::{Document, PaintNode, TextureSlot};
use serde_json::{Value, json};

use crate::support::{done, empty, tried};

fn painted(more: Value) -> Document {
    let mut steps = json!([
        { "op": "shape.tube", "part": "body/can", "material": "paint", "path": [[0, 0, 0], [0, 1, 0]],
          "width": 0.5, "sides": 24, "rows": 8 },
        { "op": "uv.unwrap", "part": "body/can" },
        { "op": "paint.layer", "material": "paint", "layer": "red",
          "content": { "kind": "color", "color": "#cc2222" } },
        { "op": "paint.layer", "material": "paint", "layer": "dots",
          "content": { "kind": "pattern", "form": "dots", "spacing": [0.1, 0.1],
                       "first": "#00000000", "second": "#ffffff" },
          "mask": { "kind": "gradient", "from": [0, 0, 0], "to": [0, 1, 0],
                    "colors": [[0, "#000000"], [1, "#ffffff"]] } },
    ]);
    steps
        .as_array_mut()
        .unwrap()
        .extend(more.as_array().unwrap().iter().cloned());
    done(&empty(), steps).document
}

fn layers(document: &Document) -> Vec<String> {
    let paint = document.body.materials.materials["paint"]
        .paint
        .as_ref()
        .unwrap();
    let mut at = &paint.outputs[&TextureSlot::BaseColor];
    let mut layers = Vec::new();
    while let Some(PaintNode::Blend { base, top, .. }) = paint.nodes.get(at) {
        layers.push(top.to_string());
        at = base;
    }
    layers.reverse();
    layers
}

#[test]
fn layers_stack_and_change_places() {
    assert_eq!(layers(&painted(json!([]))), ["red", "dots"]);
    let moved = painted(json!([
        { "op": "paint.layer", "material": "paint", "layer": "glow", "below": "dots", "opacity": 0.5,
          "content": { "kind": "adjust", "brightness": 1.4 } },
        { "op": "paint.layer", "material": "paint", "layer": "red", "above": "dots" },
    ]));
    assert_eq!(layers(&moved), ["glow", "dots", "red"]);
    let paint = moved.body.materials.materials["paint"]
        .paint
        .as_ref()
        .unwrap();
    let PaintNode::Adjust { input, .. } = &paint.nodes["glow"] else {
        panic!("glow adjusts");
    };
    assert_eq!(input.as_str(), "base");
    let removed = painted(json!([{ "op": "paint.remove", "material": "paint", "layer": "red" }]));
    assert_eq!(layers(&removed), ["dots"]);
}

#[test]
fn a_toon_material_is_shaded_with_its_own_picture() {
    let document = painted(json!([]));
    let material = &document.body.materials.materials["paint"];
    let image = |slot| &material.textures[&slot].image;
    assert_eq!(image(TextureSlot::BaseColor), image(TextureSlot::Shade));
}

#[test]
fn a_tube_unrolls_without_a_hint() {
    let made = done(
        &empty(),
        json!([
            { "op": "shape.tube", "part": "body/can", "path": [[0, 0, 0], [0, 1, 0]], "width": 0.5,
              "sides": 24, "rows": 8 },
            { "op": "uv.unwrap", "part": "body/can" },
            { "op": "shape.ball", "part": "body/ball", "at": [0, 0, 0], "size": [1, 1, 1] },
            { "op": "uv.unwrap", "part": "body/ball" },
        ]),
    );
    let unwrapped: Vec<&String> = made
        .notes
        .iter()
        .filter(|note| note.contains("charts"))
        .collect();
    assert!(unwrapped[0].contains("in 1 charts"), "{}", unwrapped[0]);
    assert!(unwrapped[0].contains("stretched 1.0"), "{}", unwrapped[0]);
    assert!(unwrapped[1].contains("stretched 1."), "{}", unwrapped[1]);
}

#[test]
fn a_layer_needs_a_known_neighbour_and_content() {
    let document = painted(json!([]));
    let refused = |step: Value| tried(&document, json!([step])).unwrap_err().reason;
    let reason = refused(json!({ "op": "paint.layer", "material": "paint", "layer": "new" }));
    assert!(reason.contains("content"), "{reason}");
    let reason = refused(
        json!({ "op": "paint.layer", "material": "paint", "layer": "red", "above": "blue" }),
    );
    assert!(
        reason.contains("red, dots") || reason.contains("dots"),
        "{reason}"
    );
}

#[test]
fn a_painting_never_reads_the_picture_it_is_painted_into() {
    let document = painted(json!([
        { "op": "material.set", "material": "paint", "textures": { "base-color": { "image": "paint-base-color" } } },
        { "op": "paint.layer", "material": "paint", "layer": "stain",
          "content": { "kind": "color", "color": "#332211" }, "opacity": 0.5 },
    ]));
    let material = &document.body.materials.materials["paint"];
    let paint = material.paint.as_ref().unwrap();
    let shown = &material.textures[&TextureSlot::BaseColor].image;
    assert!(
        paint
            .nodes
            .values()
            .filter_map(PaintNode::image)
            .all(|read| read != shown),
        "{shown} is read"
    );
    assert_eq!(layers(&document), ["stain"]);
}

#[test]
fn a_painting_and_its_pictures_share_a_uv_map() {
    let document = painted(json!([
        { "op": "uv.unwrap", "part": "body/can", "uv": "second" },
        { "op": "paint.set", "material": "paint", "uv": "second" },
    ]));
    let material = &document.body.materials.materials["paint"];
    for slot in [TextureSlot::BaseColor, TextureSlot::Shade] {
        let uv = material.textures[&slot].uv.as_ref().unwrap();
        assert_eq!(uv.as_str(), "second");
    }
}

#[test]
fn many_locks_are_unwrapped_like_each_of_them() {
    let charts = |count: usize| -> usize {
        let strands: Vec<Value> = (0..count)
            .map(|at| {
                let x = at as f64 * 0.1;
                json!({ "path": [[x, 1, 0], [x, 0.5, 0.05], [x, 0, 0]] })
            })
            .collect();
        let made = done(
            &empty(),
            json!([
                { "op": "shape.strands", "part": "body/hair", "strands": strands },
                { "op": "uv.unwrap", "part": "body/hair" },
            ]),
        );
        let note = made.notes.last().unwrap();
        assert!(note.contains("stretched 1.0"), "{note}");
        let count = note.split(' ').find_map(|word| word.parse().ok());
        count.unwrap()
    };
    assert_eq!(charts(40), 40 * charts(1));
}

#[test]
fn toon_values_are_refused_where_nothing_would_show_them() {
    for field in [
        json!({ "outline_color": "#ff0000" }),
        json!({ "rim_power": 2.0 }),
    ] {
        let mut step = json!({ "op": "material.set", "material": "paint", "style": "pbr" });
        let fields = field.as_object().unwrap().clone();
        step.as_object_mut().unwrap().extend(fields);
        let refused = tried(&painted(json!([])), json!([step])).unwrap_err();
        assert!(refused.reason.contains("toon"), "{}", refused.reason);
    }
}

#[test]
fn a_drawing_leaves_no_image_behind_when_its_layer_shows_something_else() {
    let drawing = json!({ "op": "paint.layer", "material": "paint", "layer": "hand",
                          "content": { "kind": "drawing" } });
    let images = |document: &Document| document.body.materials.images.len();
    let before = images(&painted(json!([])));
    assert_eq!(images(&painted(json!([drawing]))), before + 1);
    let replaced = painted(json!([
        drawing,
        { "op": "paint.layer", "material": "paint", "layer": "hand",
          "content": { "kind": "color", "color": "#00ff00" } },
    ]));
    assert_eq!(images(&replaced), before);

    let size = json!([{ "op": "paint.set", "material": "paint", "size": 100_000 }]);
    let refused = tried(&painted(json!([])), size).unwrap_err();
    assert!(refused.reason.contains("4096"), "{}", refused.reason);
}
