use rikka_mesh_edit::{EditMesh, SelectMode};
use rikka_mesh_reduce::{
    Delimit, DissolveEdgesOptions, DissolveFacesOptions, DissolveVertsOptions,
    LimitedDissolveOptions, dissolve_edges, dissolve_faces, dissolve_limited, dissolve_verts,
};

use crate::support::{Mesh, Outcome, Pick, assert_outcome, edit_mesh, oracle, select, selected};

const FILE: &str = "delete_dissolve";

fn prepared(fixture: &Mesh, mode: SelectMode, pick: Pick) -> EditMesh {
    let mut mesh = edit_mesh(fixture, mode);
    select(&mut mesh, pick);
    mesh
}

#[test]
fn dissolve_verts_matches_blender() {
    let grid: Mesh = oracle(FILE, "GRID");
    let cases: [(&[u32], DissolveVertsOptions, &str); 2] = [
        (&[6, 8], DissolveVertsOptions::default(), "DISSOLVE_VERTS"),
        (
            &[2, 7, 13],
            DissolveVertsOptions {
                use_face_split: true,
                use_boundary_tear: true,
            },
            "DISSOLVE_VERTS_SPLIT_TEAR",
        ),
    ];
    for (verts, options, name) in cases {
        let mut mesh = prepared(
            &grid,
            SelectMode::VERT,
            Pick {
                verts,
                ..Pick::default()
            },
        );
        dissolve_verts(&mut mesh, &options).expect("operator runs");
        assert_outcome(&mesh, &oracle::<Outcome>(FILE, name));
    }
}

#[test]
fn dissolve_edges_matches_blender() {
    let cases: [(&str, &[u32], DissolveEdgesOptions, &str); 3] = [
        (
            "GRID",
            &[5, 16, 25],
            DissolveEdgesOptions::default(),
            "DISSOLVE_EDGES",
        ),
        (
            "BENT",
            &[5, 16, 25],
            DissolveEdgesOptions {
                angle_threshold: 30.0f32.to_radians(),
                ..DissolveEdgesOptions::default()
            },
            "DISSOLVE_EDGES_ANGLE",
        ),
        (
            "TRIANGLES",
            &[17, 20, 21],
            DissolveEdgesOptions {
                use_preserve_quads: false,
                ..DissolveEdgesOptions::default()
            },
            "DISSOLVE_EDGES_NO_QUADS",
        ),
    ];
    for (fixture, edges, options, name) in cases {
        let mut mesh = prepared(
            &oracle(FILE, fixture),
            SelectMode::EDGE,
            Pick {
                edges,
                ..Pick::default()
            },
        );
        dissolve_edges(&mut mesh, &options).expect("operator runs");
        assert_outcome(&mesh, &oracle::<Outcome>(FILE, name));
    }
}

#[test]
fn dissolve_faces_matches_blender() {
    let grid: Mesh = oracle(FILE, "GRID");
    let cases: [(&[u32], bool, &str); 2] = [
        (&[5, 6, 9, 10], false, "DISSOLVE_FACES"),
        (&[0, 4, 3, 7, 11], false, "DISSOLVE_FACES_TWO_REGIONS"),
    ];
    for (faces, use_verts, name) in cases {
        let mut mesh = prepared(
            &grid,
            SelectMode::FACE,
            Pick {
                faces,
                ..Pick::default()
            },
        );
        dissolve_faces(&mut mesh, &DissolveFacesOptions { use_verts }).expect("operator runs");
        assert_outcome(&mesh, &oracle::<Outcome>(FILE, name));
    }
}

#[test]
fn limited_dissolve_matches_blender() {
    let wavy: Mesh = oracle(FILE, "WAVY");
    let cases: [(LimitedDissolveOptions, &str); 2] = [
        (LimitedDissolveOptions::default(), "LIMITED"),
        (
            LimitedDissolveOptions {
                angle_limit: 40.0f32.to_radians(),
                delimit: Delimit::UV,
                ..LimitedDissolveOptions::default()
            },
            "LIMITED_WIDE",
        ),
    ];
    for (options, name) in cases {
        let mut mesh = selected(&wavy, SelectMode::VERT);
        dissolve_limited(&mut mesh, &options).expect("operator runs");
        assert_outcome(&mesh, &oracle::<Outcome>(FILE, name));
    }
}
