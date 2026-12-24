use modeler_edit::{Applied, Refusal, Step, Supplies, apply};
use rikka_rk3d::{Document, ModelId, ModelInfo, ModelKind, Part};
use serde_json::{Value, json};

pub(crate) fn read(steps: Value) -> Vec<Step> {
    let Value::Array(steps) = steps else {
        panic!("a list of steps");
    };
    steps
        .into_iter()
        .map(|step| {
            let Value::Object(mut fields) = step else {
                panic!("a step is an object");
            };
            let op = fields.remove("op").unwrap();
            Step::read(op.as_str().unwrap(), fields).unwrap()
        })
        .collect()
}

pub(crate) fn tried(document: &Document, steps: Value) -> Result<Applied, Refusal> {
    apply(document, &read(steps), &Supplies::default())
}

pub(crate) fn done(document: &Document, steps: Value) -> Applied {
    tried(document, steps).unwrap_or_else(|refusal| panic!("{refusal:?}"))
}

pub(crate) fn part<'a>(document: &'a Document, place: &str) -> &'a Part {
    document.part(&place.parse().unwrap()).unwrap()
}

pub(crate) fn empty() -> Document {
    let id = ModelId([7; 16]);
    Document::new(ModelInfo::new(id, ModelKind::Character, "Test"))
}

/// A torso with two legs, on nine bones.
pub(crate) fn figure() -> Document {
    let leg = |x: f32, side: &str| {
        json!([
            { "op": "rig.bone", "bone": format!("{side}-thigh"), "parent": "hips",
              "at": [x, 0.9, 0.0], "human": format!("{side}UpperLeg") },
            { "op": "rig.bone", "bone": format!("{side}-shin"), "parent": format!("{side}-thigh"),
              "at": [x, 0.5, 0.0], "tail": [x, 0.05, 0.0], "human": format!("{side}LowerLeg") },
        ])
    };
    let bones = json!([
        { "op": "rig.bone", "bone": "hips", "at": [0.0, 1.0, 0.0], "human": "hips" },
        { "op": "rig.bone", "bone": "spine", "parent": "hips", "at": [0.0, 1.1, 0.0], "human": "spine" },
        { "op": "rig.bone", "bone": "chest", "parent": "spine", "at": [0.0, 1.3, 0.0],
          "tail": [0.0, 1.5, 0.0], "human": "chest" },
        { "op": "rig.bone", "bone": "head", "parent": "chest", "at": [0.0, 1.5, 0.0], "human": "head" },
    ]);
    let body = json!([
        { "op": "shape.loft", "part": "body/skin", "slot": "body", "bind": ["hips", "spine", "chest"],
          "rows": 13, "start": "grid", "end": "grid", "sections": [
            { "at": [0.0, 0.9, 0.0], "width": 0.32, "depth": 0.2 },
            { "at": [0.0, 1.15, 0.0], "width": 0.24, "depth": 0.16 },
            { "at": [0.0, 1.45, 0.0], "width": 0.32, "depth": 0.2 },
        ] },
        { "op": "shape.tube", "part": "body/legs", "slot": "body", "mirror": false, "width": 0.13,
          "bind": ["left-thigh", "left-shin"], "sides": 16, "rows": 16,
          "path": [[0.08, 0.92, 0.0], [0.08, 0.5, 0.0], [0.08, 0.05, 0.0]] },
        { "op": "shape.tube", "part": "body/legs", "width": 0.13,
          "bind": ["right-thigh", "right-shin"], "sides": 16, "rows": 16,
          "path": [[-0.08, 0.92, 0.0], [-0.08, 0.5, 0.0], [-0.08, 0.05, 0.0]] },
        { "op": "pose.standard" },
    ]);
    let steps = [bones, leg(0.08, "left"), leg(-0.08, "right"), body]
        .into_iter()
        .flat_map(|steps| steps.as_array().unwrap().clone())
        .collect();
    done(&empty(), Value::Array(steps)).document
}
