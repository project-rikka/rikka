use rikka_mesh_check::Faults;
use rikka_rk3d::Document;
use serde_json::json;

use crate::support::{done, empty, figure, part, tried};

fn volume(document: &Document, place: &str) -> f32 {
    let mesh = &part(document, place).mesh;
    let triangles = mesh.triangles();
    triangles
        .corners
        .iter()
        .map(|corners| {
            let [a, b, c] =
                corners.map(|corner| mesh.positions[mesh.corners[corner as usize] as usize]);
            a.dot(b.cross(c)) / 6.0
        })
        .sum()
}

#[test]
fn every_solid_closes_and_faces_outwards() {
    let square = json!([[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]]);
    let shapes = [
        (
            json!({ "op": "shape.box", "at": [0, 0, 0], "size": [1, 1, 1] }),
            1.0,
        ),
        (
            json!({ "op": "shape.box", "at": [0, 0, 0], "size": [1, 1, 1], "round": 0.05 }),
            0.98,
        ),
        (
            json!({ "op": "shape.ball", "at": [0, 0, 0], "size": [1, 1, 1], "sides": 48 }),
            0.52,
        ),
        (
            json!({ "op": "shape.plate", "at": [0, 0, 0], "outline": square, "thickness": 0.5 }),
            0.5,
        ),
        (
            json!({ "op": "shape.revolve", "sides": 64, "outline": [[0, 0], [0.5, 0], [0.5, 1], [0, 1]] }),
            0.785,
        ),
        (
            json!({ "op": "shape.tube", "path": [[0, 0, 0], [0, 1, 0]], "width": 1.0, "sides": 64,
                 "start": "fan", "end": "fan" }),
            0.785,
        ),
        (
            json!({ "op": "shape.tube", "path": [[0, 1, 0], [0, 0, 0]], "width": 1.0, "sides": 64,
                 "start": "grid", "end": "grid" }),
            0.785,
        ),
        (
            json!({ "op": "shape.loft", "start": "grid", "end": "grid", "sides": 64, "sections": [
                 { "at": [0, 1, 0], "width": 1.0 }, { "at": [0, 0, 0], "width": 1.0 }] }),
            0.785,
        ),
    ];
    for (mut step, expected) in shapes {
        step["part"] = json!("body/thing");
        let made = done(&empty(), json!([step]));
        let faults = Faults::of(&part(&made.document, "body/thing").mesh.to_polymesh());
        assert!(faults.is_empty(), "{step}: {faults:?}");
        let volume = volume(&made.document, "body/thing");
        assert!((volume - expected).abs() < 0.02, "{step}: {volume}");
    }
}

#[test]
fn edits_of_a_box_keep_it_whole() {
    let top = json!({ "facing": [0, 1, 0] });
    let steps = [
        (
            json!({ "op": "mesh.extrude", "where": top, "height": 1.0 }),
            2.0,
        ),
        (
            json!({ "op": "mesh.inset", "where": top, "width": 0.1, "depth": -0.2 }),
            0.837,
        ),
        (
            json!({ "op": "mesh.cut", "at": [0.5, 0, 0.5], "along": [0, 1, 0], "count": 3 }),
            1.0,
        ),
        (json!({ "op": "mesh.bevel", "width": 0.02 }), 0.997),
        (json!({ "op": "mesh.subdivide", "simple": true }), 1.0),
        (
            json!({ "op": "mesh.move", "where": top, "scale": 0.5 }),
            0.583,
        ),
        (
            json!({ "op": "shape.combine", "with": "body/other", "how": "subtract" }),
            0.875,
        ),
        (
            json!({ "op": "shape.combine", "with": "body/other", "how": "union" }),
            1.875,
        ),
    ];
    for (mut step, expected) in steps {
        step["part"] = json!("body/thing");
        let made = done(
            &empty(),
            json!([
                { "op": "shape.box", "part": "body/thing", "at": [0, 0, 0], "size": [1, 1, 1] },
                { "op": "shape.box", "part": "body/other", "at": [0.5, 0.5, 0.5], "size": [1, 1, 1] },
                step,
            ]),
        );
        let faults = Faults::of(&part(&made.document, "body/thing").mesh.to_polymesh());
        assert!(faults.is_empty(), "{step}: {faults:?}");
        let volume = volume(&made.document, "body/thing");
        assert!((volume - expected).abs() < 0.01, "{step}: {volume}");
    }
}

#[test]
fn a_hole_is_opened_grown_and_closed() {
    let made = done(
        &empty(),
        json!([
            { "op": "shape.box", "part": "body/cup", "at": [0, 0, 0], "size": [1, 1, 1] },
            { "op": "mesh.delete", "part": "body/cup", "where": { "facing": [0, 1, 0] } },
            { "op": "mesh.rim", "part": "body/cup", "at": [0, 0.5, 0], "by": [0, 0.5, 0], "region": "collar" },
            { "op": "mesh.fill", "part": "body/cup", "at": [0, 1, 0], "how": "polygon" },
        ]),
    );
    let mesh = &part(&made.document, "body/cup").mesh;
    assert!(Faults::of(&mesh.to_polymesh()).is_empty());
    assert!(mesh.regions["collar"].faces.len() >= 4);
    assert!((volume(&made.document, "body/cup") - 1.5).abs() < 1e-4);
}

#[test]
fn a_change_is_mirrored_and_a_broken_mesh_repaired() {
    let made = done(
        &figure(),
        json!([
            { "op": "mesh.move", "part": "body/skin", "where": { "ball": [0.16, 1.4, 0, 0.05] },
              "by": [0.03, 0, 0], "radius": 0.08, "mirror": true },
        ]),
    );
    let positions = &part(&made.document, "body/skin").mesh.positions;
    let low = positions.iter().map(|at| at.x).fold(0.0, f32::min);
    let high = positions.iter().map(|at| at.x).fold(0.0, f32::max);
    assert!((low + high).abs() < 1e-5 && high > 0.18, "{low} {high}");

    let broken = done(
        &empty(),
        json!([
            { "op": "shape.mesh", "part": "body/thing",
              "points": [[0, 0, 0], [1, 0, 0], [0, 1, 0], [0, 0, 1]],
              "faces": [[0, 1, 2], [0, 1, 3], [0, 2, 3], [1, 2, 3]] },
            { "op": "mesh.repair", "part": "body/thing" },
        ]),
    );
    assert!((volume(&broken.document, "body/thing") - 1.0 / 6.0).abs() < 1e-5);
    assert!(
        broken.notes.iter().any(|note| note.ends_with("now 0")),
        "{:?}",
        broken.notes
    );
}

#[test]
fn faces_move_between_parts_with_their_material() {
    let made = done(
        &empty(),
        json!([
            { "op": "shape.box", "part": "body/thing", "material": "steel", "at": [0, 0, 0], "size": [1, 1, 1] },
            { "op": "mesh.detach", "part": "body/thing", "where": { "facing": [0, 1, 0] }, "to": "body/lid" },
            { "op": "mesh.material", "part": "body/lid", "material": "brass" },
            { "op": "mesh.join", "part": "body/thing", "with": ["body/lid"] },
            { "op": "mesh.merge", "part": "body/thing", "distance": 0.001 },
        ]),
    );
    let thing = part(&made.document, "body/thing");
    assert_eq!(made.document.body.parts.len(), 1);
    assert_eq!(thing.definition.materials.len(), 2);
    assert_eq!(thing.mesh.point_count(), 8);
    assert!(Faults::of(&thing.mesh.to_polymesh()).is_empty());
}

#[test]
fn an_edited_part_keeps_the_ids_of_what_stayed() {
    let before = figure();
    let made = done(
        &before,
        json!([{ "op": "mesh.extrude", "part": "body/skin", "height": 0.01,
                 "where": { "box": [[-1, 1.2, 0], [1, 1.35, 1]] } }]),
    );
    let (old, new) = (
        &part(&before, "body/skin").mesh,
        &part(&made.document, "body/skin").mesh,
    );
    assert_eq!(old.lineage, new.lineage);
    let kept = old
        .points
        .iter()
        .filter(|id| new.points.contains(id))
        .count();
    assert_eq!(kept, old.point_count());
}

#[test]
fn a_creased_sheet_gets_a_thickness_without_spikes() {
    let made = done(
        &empty(),
        json!([
            { "op": "shape.mesh", "part": "body/fold",
              "points": [[0, 0, 0], [0, 0, 1], [1, 0.001, 0], [1, 0.001, 1], [1, -0.001, 0], [1, -0.001, 1]],
              "faces": [[0, 1, 3, 2], [0, 4, 5, 1]] },
            { "op": "mesh.thicken", "part": "body/fold", "thickness": 0.01, "outwards": true },
        ]),
    );
    let mesh = &part(&made.document, "body/fold").mesh;
    let low = mesh.positions.iter().map(|at| at.x).fold(0.0, f32::min);
    assert!(mesh.point_count() > 6 && low > -0.021, "{low}");
}

#[test]
fn modifiers_stay_adjustable_until_they_are_applied() {
    let half = json!([
        { "op": "shape.box", "part": "body/box", "at": [0.5, 0.0, 0.0], "size": [1.0, 1.0, 1.0] },
        { "op": "mesh.delete", "part": "body/box", "where": { "facing": [-1.0, 0.0, 0.0] } },
        { "op": "modifier.set", "part": "body/box", "modifier": "sides", "does": { "kind": "mirror" } },
    ]);
    let made = done(&empty(), half).document;
    let faces = |document: &Document| {
        let part = part(document, "body/box");
        (part.edited_mesh().face_count(), part.mesh.face_count())
    };
    assert_eq!(faces(&made), (5, 10));

    let finer = json!([
        { "op": "modifier.set", "part": "body/box", "modifier": "round", "does": { "kind": "subdivide" } },
        { "op": "modifier.set", "part": "body/box", "modifier": "round", "does": { "levels": 2 } },
        { "op": "mesh.move", "part": "body/box", "by": [0.0, 1.0, 0.0] },
    ]);
    let finer = done(&made, finer).document;
    assert_eq!(faces(&finer), (5, 160));
    let lifted = part(&finer, "body/box").mesh.positions.iter();
    assert!(lifted.map(|at| at.y).sum::<f32>() > 0.0);

    let first = json!([{ "op": "modifier.apply", "part": "body/box", "modifier": "sides" }]);
    let first = done(&finer, first).document;
    assert_eq!(faces(&first), (10, 160));
    let all = done(
        &first,
        json!([{ "op": "modifier.apply", "part": "body/box" }]),
    )
    .document;
    assert_eq!(faces(&all), (160, 160));
    assert!(part(&all, "body/box").construction.is_none());

    let gone = json!([
        { "op": "modifier.remove", "part": "body/box", "modifier": "round" },
        { "op": "modifier.remove", "part": "body/box", "modifier": "sides" },
    ]);
    assert_eq!(faces(&done(&finer, gone).document), (5, 5));
    let refused = json!([{ "op": "modifier.set", "part": "body/box", "modifier": "cut",
        "does": { "kind": "combine" } }]);
    assert!(
        tried(&made, refused)
            .unwrap_err()
            .reason
            .contains("needs `part`")
    );
}
