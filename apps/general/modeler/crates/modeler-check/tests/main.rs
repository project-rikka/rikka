use modeler_check::{Asked, Finding, Kind, check};
use modeler_edit::{Step, Supplies, apply};
use rikka_rk3d::{Document, ModelId, ModelInfo, ModelKind};
use serde_json::{Value, json};

fn made(steps: Value) -> Document {
    let document = Document::new(ModelInfo::new(
        ModelId([1; 16]),
        ModelKind::Character,
        "Test",
    ));
    let steps: Vec<Step> = steps
        .as_array()
        .unwrap()
        .iter()
        .map(|step| {
            let mut fields = step.as_object().unwrap().clone();
            let op = fields.remove("op").unwrap();
            Step::read(op.as_str().unwrap(), fields).unwrap()
        })
        .collect();
    apply(&document, &steps, &Supplies::default())
        .unwrap()
        .document
}

fn body(more: Value) -> Document {
    let mut steps = json!([
        { "op": "rig.bone", "bone": "hips", "at": [0, 1, 0], "human": "hips" },
        { "op": "rig.bone", "bone": "spine", "parent": "hips", "at": [0, 1.3, 0], "human": "spine" },
        { "op": "shape.tube", "part": "body/skin", "slot": "body", "bind": ["hips", "spine"],
          "path": [[0, 1, 0], [0, 1.6, 0]], "width": 0.3, "sides": 24, "rows": 13 },
        { "op": "pose.set", "pose": "bow", "bones": { "spine": [60, 0, 0] } },
    ]);
    let steps = steps.as_array_mut().unwrap();
    steps.extend(more.as_array().unwrap().iter().cloned());
    made(Value::Array(steps.clone()))
}

fn of(findings: &[Finding], kind: Kind) -> Vec<&Finding> {
    findings.iter().filter(|found| found.kind == kind).collect()
}

#[test]
fn a_clean_figure_has_no_findings() {
    let document = body(json!([
        { "op": "shape.cover", "part": "suit/shirt", "from": "body/skin", "slot": "top", "gap": 0.006 },
    ]));
    let findings = check(&document, &Asked::default());
    assert!(findings.is_empty(), "{findings:#?}");
}

#[test]
fn a_shirt_that_only_sinks_when_bowing_names_the_pose() {
    let document = body(json!([
        { "op": "shape.tube", "part": "suit/shirt", "slot": "top", "bind": "hips",
          "path": [[0, 1.05, 0], [0, 1.55, 0]], "width": 0.32, "sides": 24, "rows": 11 },
    ]));
    let findings = check(&document, &Asked::default());
    let sinks = of(&findings, Kind::Sinks);
    assert_eq!(sinks.len(), 1, "{findings:#?}");
    assert_eq!(sinks[0].poses, ["bow"]);
    assert_eq!(sinks[0].against.as_deref(), Some("body/skin"));
}

#[test]
fn broken_surfaces_are_told_apart() {
    let document = made(json!([
        { "op": "shape.mesh", "part": "body/fan",
          "points": [[0, 0, 0], [0, 1, 0], [1, 0, 0], [-1, 0, 0], [0, 0, 1]],
          "faces": [[0, 1, 2], [0, 1, 3], [0, 1, 4]] },
        { "op": "shape.box", "part": "body/crate", "at": [3, 0, 0], "size": [1, 1, 1] },
        { "op": "mesh.repair", "part": "body/crate", "where": { "box": [[-9, -9, -9], [9, 9, 9]] } },
        { "op": "shape.box", "part": "body/cup", "at": [6, 0, 0], "size": [1, 1, 1] },
        { "op": "mesh.delete", "part": "body/cup", "where": { "facing": [0, 1, 0] } },
        { "op": "part.set", "part": "body/cup", "closed": true, "triangles": 4 },
    ]));
    let findings = check(&document, &Asked::default());
    let places = |kind: Kind| -> Vec<&str> {
        of(&findings, kind)
            .iter()
            .map(|found| found.place.as_str())
            .collect()
    };
    assert!(
        places(Kind::BrokenMesh).contains(&"body/fan"),
        "{findings:#?}"
    );
    assert_eq!(places(Kind::InsideOut), ["body/crate"]);
    assert_eq!(places(Kind::Hole), ["body/cup"]);
    assert_eq!(places(Kind::TooManyTriangles), ["body/cup"]);
    assert_eq!(places(Kind::NoUv), ["body/fan"]);
}
