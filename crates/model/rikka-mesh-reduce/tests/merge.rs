use glam::Vec3;
use rikka_mesh_edit::{EditMesh, IdMap, IdSet, SelectMode, VertId};
use rikka_mesh_reduce::{
    AutoMergeOptions, MergeOptions, MergeType, RemoveDoublesOptions, WeldOptions, auto_merge,
    merge, remove_doubles, weld,
};

use crate::support::{
    Mesh, Outcome, Pick, assert_outcome, edit_mesh, oracle, select, select_everything, selected,
    vert,
};

const FILE: &str = "merge";

#[test]
fn merge_types_match_blender() {
    let cases: [(MergeOptions, &str); 2] = [
        (
            MergeOptions {
                uvs: true,
                ..MergeOptions::default()
            },
            "MERGE_CENTER_UVS",
        ),
        (
            MergeOptions {
                kind: MergeType::Last,
                ..MergeOptions::default()
            },
            "MERGE_LAST",
        ),
    ];
    let fixture: Mesh = oracle(FILE, "WEIGHTED");
    for (options, name) in cases {
        let mut mesh = edit_mesh(&fixture, SelectMode::VERT);
        select(
            &mut mesh,
            Pick {
                verts: &[6, 7, 12],
                history: &[6, 7, 12],
                ..Pick::default()
            },
        );
        merge(&mut mesh, &options).expect("merge runs");
        assert_outcome(&mesh, &oracle::<Outcome>(FILE, name));
    }
}

#[test]
fn merge_by_distance_matches_blender() {
    let fixture: Mesh = oracle(FILE, "DOUBLES_FIXTURE");
    let mut mesh = selected(&fixture, SelectMode::VERT);
    let removed = remove_doubles(
        &mut mesh,
        &RemoveDoublesOptions {
            threshold: 0.001,
            ..RemoveDoublesOptions::default()
        },
    )
    .expect("valid threshold");
    assert_eq!(removed.verts, 3);
    assert_outcome(&mesh, &oracle::<Outcome>(FILE, "DOUBLES"));
}

#[test]
fn merge_by_distance_splits_self_merged_face() {
    let fixture: Mesh = oracle(FILE, "SELF_MERGE");
    let mut mesh = selected(&fixture, SelectMode::VERT);
    remove_doubles(
        &mut mesh,
        &RemoveDoublesOptions {
            threshold: 0.001,
            ..RemoveDoublesOptions::default()
        },
    )
    .expect("valid threshold");
    assert_outcome(&mesh, &oracle::<Outcome>(FILE, "DOUBLES_SELF"));
}

#[test]
fn merge_by_distance_can_sharpen_custom_normal_splits() {
    let fixture: Mesh = oracle(FILE, "WEIGHTED");
    for (use_sharp_edge_from_normals, sharpened) in [(false, 0), (true, 1)] {
        let mut mesh = edit_mesh(&fixture, SelectMode::VERT);
        let loops: Vec<_> = mesh.faces().map(|face| mesh.face_loops_vec(face)).collect();
        let normals = mesh.custom_normals_mut();
        for (face, corners) in loops.iter().enumerate() {
            let normal = match face % 4 < 2 {
                true => Vec3::Z,
                false => Vec3::X,
            };
            for lp in corners {
                normals[lp.index()] = normal;
            }
        }
        select_everything(&mut mesh);
        let before = mesh
            .edges()
            .filter(|&edge| mesh.is_edge_sharp(edge))
            .count();
        remove_doubles(
            &mut mesh,
            &RemoveDoublesOptions {
                use_sharp_edge_from_normals,
                ..RemoveDoublesOptions::default()
            },
        )
        .expect("valid threshold");
        let after = mesh
            .edges()
            .filter(|&edge| mesh.is_edge_sharp(edge))
            .count();
        assert_eq!(after - before, sharpened * 3);
    }
}

#[test]
fn weld_matches_blender() {
    let fixture: Mesh = oracle(FILE, "DOUBLES_FIXTURE");
    let mut mesh = selected(&fixture, SelectMode::VERT);
    let targets: IdMap<VertId, VertId> = [(7, 2), (4, 1), (8, 1)]
        .into_iter()
        .map(|(from, to)| (vert(&mesh, from), vert(&mesh, to)))
        .collect();
    weld(&mut mesh, &targets, &WeldOptions::default()).expect("valid targets");
    assert_outcome(&mesh, &oracle::<Outcome>(FILE, "WELD"));
}

#[test]
fn auto_merge_matches_blender() {
    let fixture: Mesh = oracle(FILE, "AUTOMERGE_FIXTURE");
    for (offset, name) in [
        (Vec3::new(0.995, 0.0, 0.0), "AUTOMERGE"),
        (Vec3::new(0.503, -1.0, 0.0), "AUTOMERGE_VERT"),
    ] {
        let mut mesh: EditMesh = edit_mesh(&fixture, SelectMode::VERT);
        select(
            &mut mesh,
            Pick {
                verts: &[6],
                ..Pick::default()
            },
        );
        let moved: IdSet<VertId> = [vert(&mesh, 6)].into_iter().collect();
        mesh.translate(moved.iter(), offset);
        mesh.update_normals();
        auto_merge(
            &mut mesh,
            &moved,
            &AutoMergeOptions {
                threshold: 0.01,
                use_centroid: false,
            },
        )
        .expect("valid threshold");
        assert_outcome(&mesh, &oracle::<Outcome>(FILE, name));
    }
}
