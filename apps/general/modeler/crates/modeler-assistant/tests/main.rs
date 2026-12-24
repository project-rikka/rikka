use std::collections::BTreeSet;

use modeler_assistant::{KIT, Order, order};
use modeler_edit::Step;
use rikka_tool::json;

fn ops() -> Vec<(String, serde_json::Value)> {
    let tools = KIT.declared().expect("prompts fill");
    let edit = tools
        .iter()
        .find(|tool| tool.name() == "Edit")
        .expect("the edit tool");
    edit.schema()["properties"]["steps"]["items"]["anyOf"]
        .as_array()
        .expect("one variant per step")
        .iter()
        .map(|variant| {
            let name = variant["properties"]["op"]["enum"][0]
                .as_str()
                .expect("a name");
            (name.to_owned(), variant["properties"].clone())
        })
        .collect()
}

#[test]
fn the_kit_declares_exactly_the_steps_there_are() {
    KIT.offering("Modeler").expect("the instructions fit");
    let declared: BTreeSet<String> = ops().into_iter().map(|(name, _)| name).collect();
    let known: BTreeSet<String> = Step::NAMES.iter().map(|name| (*name).to_owned()).collect();
    assert_eq!(declared, known);
}

#[test]
fn every_declared_field_is_read() {
    for (name, fields) in ops() {
        for field in fields
            .as_object()
            .expect("fields")
            .keys()
            .filter(|field| *field != "op")
        {
            let step = json!({ "op": name, field: { "never": ["fits"] } });
            let input = json!({ "name": "Try", "steps": [step] });
            let refused = order("edit", input)
                .expect_err("no field takes this")
                .to_string();
            let is_free = matches!(
                field.as_str(),
                "bones" | "replace" | "materials" | "textures" | "morphs" | "expressions"
            );
            let is_needed = refused.contains("is missing");
            assert!(
                is_free || is_needed || refused.contains(&format!("`{field}`")),
                "{name}: {refused}"
            );
        }
    }
}

#[test]
fn calls_are_read_and_refused_in_words() {
    let read = order(
        "edit",
        json!({
            "name": "Shirt",
            "steps": [
                { "op": "shape.cover", "part": "uniform/shirt", "from": "body/skin",
                  "where": ["chest", { "bone": "leftUpperArm", "over": 0.3 }], "slot": "top" },
                { "op": "paint.layer", "material": "uniform#shirt", "layer": "ground",
                  "content": { "kind": "color", "color": "#ffffff" } },
            ],
            "view": { "from": ["front", { "yaw": 30 }], "mode": "clay" },
        }),
    );
    let Order::Edit(edit) = read.expect("a good call") else {
        panic!("an edit");
    };
    assert_eq!(edit.steps.len(), 2);
    assert_eq!(edit.view.expect("a view").from.len(), 2);
    let refused = order(
        "edit",
        json!({ "name": "Shirt", "steps": [
            { "op": "shape.cover", "part": "uniform/shirt", "form": "body/skin" },
            { "op": "paint.layer", "material": "m", "layer": "a", "content": { "kind": "colour" } },
        ] }),
    );
    let refused = refused.expect_err("two wrong steps");
    assert!(
        refused.contains("step 1 (shape.cover)") && refused.contains("`form`"),
        "{refused}"
    );
    assert!(
        refused.contains("step 2 (paint.layer)") && refused.contains("`content`"),
        "{refused}"
    );
    assert!(order("open", json!({ "path": "model.rk3d" })).is_err());
}
