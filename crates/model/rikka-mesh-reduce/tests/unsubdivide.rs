use rikka_mesh_edit::SelectMode;
use rikka_mesh_reduce::{UnsubdivideOptions, unsubdivide};

use crate::support::{Mesh, Outcome, Pick, assert_outcome, edit_mesh, oracle, select, selected};

const FILE: &str = "reduce";

#[test]
fn unsubdivide_matches_blender() {
    let fixture: Mesh = oracle(FILE, "UNSUB_FIXTURE");

    let mut mesh = selected(&fixture, SelectMode::VERT);
    unsubdivide(&mut mesh, &UnsubdivideOptions { iterations: 2 }).expect("valid iterations");
    assert_outcome(&mesh, &oracle::<Outcome>(FILE, "UNSUBDIVIDE_TWICE"));

    let mut mesh = edit_mesh(&fixture, SelectMode::VERT);
    select(
        &mut mesh,
        Pick {
            verts: &[0, 1, 2, 5, 6, 7, 10, 11, 12],
            ..Pick::default()
        },
    );
    unsubdivide(&mut mesh, &UnsubdivideOptions { iterations: 2 }).expect("valid iterations");
    assert_outcome(&mesh, &oracle::<Outcome>(FILE, "UNSUBDIVIDE_PART"));
}
