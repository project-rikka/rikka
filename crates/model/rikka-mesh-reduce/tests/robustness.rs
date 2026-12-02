use glam::Vec3;
use rikka_mesh_edit::{EditMesh, IdMap, IdSet, SelectAction, SelectMode, VertId};
use rikka_mesh_reduce::{
    AutoMergeOptions, Collapse, DecimateOptions, DeleteEdgeLoopOptions, DeleteLooseOptions,
    DeleteOptions, DeleteType, Delimit, DissolveDegenerateOptions, DissolveEdgesOptions,
    DissolveFacesOptions, DissolveModeOptions, DissolveVertsOptions, JoinTrianglesOptions,
    LimitedDissolveOptions, MergeOptions, MergeType, RemoveDoublesOptions, UnsubdivideOptions,
    WeldOptions, auto_merge, auto_merge_split, collapse_edges, decimate, decimate_collapse,
    decimate_planar, decimate_unsubdivide, delete, delete_edge_loop, delete_loose,
    dissolve_degenerate, dissolve_edges, dissolve_faces, dissolve_limited, dissolve_mode,
    dissolve_verts, join_triangles, merge, remove_doubles, remove_duplicate_faces, unsubdivide,
    weld,
};

use crate::support::checked;

fn messy() -> EditMesh {
    let mut mesh = EditMesh::new();
    let points = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.5, 0.5, 1.0],
        [0.5, 0.5, -1.0],
        [2.0, 0.0, 0.0],
        [3.0, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [5.0, 5.0, 5.0],
        [1.0, 0.0, 0.0],
        [4.0, 1.0, 0.0],
        [4.5, 1.0, 0.0],
    ];
    let verts: Vec<VertId> = points
        .iter()
        .map(|&point| mesh.add_vert(Vec3::from_array(point)))
        .collect();
    let faces: [&[usize]; 8] = [
        &[0, 1, 2, 3],
        &[4, 1, 0],
        &[0, 1, 4],
        &[1, 0, 5],
        &[0, 1, 2],
        &[1, 6, 7],
        &[6, 8, 7],
        &[1, 11, 12, 10],
    ];
    for face in faces {
        let corners: Vec<VertId> = face.iter().map(|&index| verts[index]).collect();
        mesh.add_face(&corners).expect("fixture face");
    }
    mesh.add_edge(verts[7], verts[9]).expect("wire edge");
    mesh.update_normals();
    checked(&mesh);
    mesh
}

fn everything(mut mesh: EditMesh, mode: SelectMode) -> EditMesh {
    mesh.set_select_mode(mode);
    mesh.select_all(SelectAction::Select);
    mesh
}

fn fixtures() -> Vec<EditMesh> {
    let mut fixtures = Vec::new();
    for mode in [SelectMode::VERT, SelectMode::EDGE, SelectMode::FACE] {
        fixtures.push(everything(messy(), mode));
        fixtures.push(everything(EditMesh::new(), mode));
    }
    fixtures
}

fn exercise(name: &str, operator: impl Fn(&mut EditMesh)) {
    for (index, mut mesh) in fixtures().into_iter().enumerate() {
        operator(&mut mesh);
        if let Err(error) = mesh.validate() {
            panic!("{name} broke fixture {index}: {error}");
        }
    }
}

fn deletes_survive_messy_input() {
    for kind in [
        DeleteType::Verts,
        DeleteType::Edges,
        DeleteType::Faces,
        DeleteType::EdgesFaces,
        DeleteType::OnlyFaces,
    ] {
        exercise("delete", |mesh| {
            delete(mesh, &DeleteOptions { kind }).expect("operator runs");
        });
    }
    exercise("delete loose", |mesh| {
        delete_loose(
            mesh,
            &DeleteLooseOptions {
                use_verts: true,
                use_edges: true,
                use_faces: true,
            },
        )
        .expect("operator runs");
    });
    exercise("delete edge loop", |mesh| {
        delete_edge_loop(mesh, &DeleteEdgeLoopOptions::default()).expect("operator runs");
    });
}

fn dissolves_survive_messy_input() {
    exercise("dissolve verts", |mesh| {
        dissolve_verts(
            mesh,
            &DissolveVertsOptions {
                use_face_split: true,
                use_boundary_tear: true,
            },
        )
        .expect("operator runs");
    });
    exercise("dissolve edges", |mesh| {
        dissolve_edges(
            mesh,
            &DissolveEdgesOptions {
                use_face_split: true,
                ..DissolveEdgesOptions::default()
            },
        )
        .expect("operator runs");
    });
    exercise("dissolve faces", |mesh| {
        dissolve_faces(mesh, &DissolveFacesOptions { use_verts: true }).expect("operator runs");
    });
    exercise("dissolve mode", |mesh| {
        dissolve_mode(mesh, &DissolveModeOptions::default()).expect("operator runs");
    });
    exercise("limited dissolve", |mesh| {
        dissolve_limited(
            mesh,
            &LimitedDissolveOptions {
                angle_limit: 1.5,
                delimit: Delimit::all(),
                ..LimitedDissolveOptions::default()
            },
        )
        .expect("operator runs");
    });
    exercise("planar decimate", |mesh| {
        decimate_planar(mesh, 3.0, true, Delimit::empty());
    });
    exercise("degenerate dissolve", |mesh| {
        dissolve_degenerate(mesh, &DissolveDegenerateOptions { threshold: 0.6 })
            .expect("valid threshold");
    });
}

fn merges_survive_messy_input() {
    for kind in [MergeType::Center, MergeType::Cursor, MergeType::Collapse] {
        exercise("merge", |mesh| {
            merge(
                mesh,
                &MergeOptions {
                    kind,
                    uvs: true,
                    ..MergeOptions::default()
                },
            )
            .expect("merge runs");
        });
    }
    exercise("collapse", |mesh| {
        collapse_edges(mesh).expect("collapse runs");
    });
    exercise("merge by distance", |mesh| {
        remove_doubles(
            mesh,
            &RemoveDoublesOptions {
                threshold: 0.75,
                ..RemoveDoublesOptions::default()
            },
        )
        .expect("valid threshold");
    });
    exercise("weld", |mesh| {
        let verts: Vec<VertId> = mesh.verts().collect();
        let targets: IdMap<VertId, VertId> = verts
            .chunks(2)
            .filter(|pair| pair.len() == 2)
            .map(|pair| (pair[1], pair[0]))
            .collect();
        weld(mesh, &targets, &WeldOptions::default()).expect("valid targets");
    });
    exercise("auto merge", |mesh| {
        let moved: IdSet<VertId> = mesh.verts().step_by(2).collect();
        auto_merge(
            mesh,
            &moved,
            &AutoMergeOptions {
                threshold: 0.75,
                use_centroid: true,
            },
        )
        .expect("valid threshold");
    });
    exercise("auto merge split", |mesh| {
        let moved: IdSet<VertId> = mesh.verts().step_by(3).collect();
        auto_merge_split(
            mesh,
            &moved,
            &AutoMergeOptions {
                threshold: 0.3,
                use_centroid: false,
            },
        )
        .expect("valid threshold");
    });
}

fn reductions_survive_messy_input() {
    exercise("join triangles", |mesh| {
        join_triangles(
            mesh,
            &JoinTrianglesOptions {
                topology_influence: 2.0,
                ..JoinTrianglesOptions::default()
            },
        )
        .expect("operator runs");
    });
    exercise("unsubdivide", |mesh| {
        unsubdivide(mesh, &UnsubdivideOptions { iterations: 3 }).expect("valid iterations");
    });
    exercise("unsubdivide modifier", |mesh| {
        decimate_unsubdivide(mesh, 3);
    });
    exercise("decimate", |mesh| {
        decimate(
            mesh,
            &DecimateOptions {
                ratio: 0.1,
                use_symmetry: true,
                ..DecimateOptions::default()
            },
        )
        .expect("valid options");
    });
    exercise("decimate collapse", |mesh| {
        decimate_collapse(
            mesh,
            &Collapse {
                factor: 0.0,
                triangulate: true,
                ..Collapse::default()
            },
        );
    });
    exercise("duplicate faces", |mesh| {
        let faces: Vec<_> = mesh.faces().collect();
        remove_duplicate_faces(mesh, &faces);
    });
}

#[test]
fn operators_survive_messy_input() {
    deletes_survive_messy_input();
    dissolves_survive_messy_input();
    merges_survive_messy_input();
    reductions_survive_messy_input();
}
