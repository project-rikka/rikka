use rikka_mesh_edit::{EditMesh, IdMap, IdSet, VertId};
use rikka_mesh_reduce::{
    AutoMergeOptions, Axis, Collapse, DecimateOptions, DeleteEdgeLoopOptions, DeleteLooseOptions,
    DeleteOptions, DeleteType, Delimit, DissolveDegenerateOptions, DissolveEdgesOptions,
    DissolveFacesOptions, DissolveModeOptions, DissolveVertsOptions, FindDoublesOptions,
    JoinTrianglesOptions, JoinTrianglesSettings, LimitedDissolveOptions, MergeOptions, MergeType,
    RemoveDoublesOptions, UnsubdivideOptions, WeldOptions, auto_merge, auto_merge_split,
    average_face_data, collapse_edges, collapse_geometry, collapse_short_edges, decimate,
    decimate_collapse, decimate_planar, decimate_unsubdivide, delete, delete_edge_loop,
    delete_loose, dissolve_degenerate, dissolve_degenerate_geometry, dissolve_edges,
    dissolve_edges_geometry, dissolve_faces, dissolve_faces_geometry, dissolve_limited,
    dissolve_limited_geometry, dissolve_mode, dissolve_verts, dissolve_verts_geometry,
    find_doubles, intersect_edges, join_triangles, join_triangles_geometry, merge,
    merge_face_data_at, point_merge, remove_doubles, remove_duplicate_faces, unsubdivide,
    unsubdivide_geometry, weld,
};
use rikka_test_meshes::{
    EditOperator, Rng, bounds, corpus, outcome, random_vert, sample_fixtures, selected_edges,
    selected_faces, selected_verts, sweep_chains, sweep_edit,
};

const CASES: usize = 24;
const SAMPLE_CASES: usize = 8;
const CHAINS: usize = 32;
const CHAIN_LENGTH: usize = 10;
const DELETE_TYPES: [DeleteType; 5] = [
    DeleteType::Verts,
    DeleteType::Edges,
    DeleteType::Faces,
    DeleteType::EdgesFaces,
    DeleteType::OnlyFaces,
];
const MERGE_TYPES: [MergeType; 5] = [
    MergeType::Center,
    MergeType::Cursor,
    MergeType::Collapse,
    MergeType::First,
    MergeType::Last,
];

fn angle(rng: &mut Rng) -> f32 {
    rng.range(0.0, std::f32::consts::PI)
}

fn delimit(rng: &mut Rng) -> Delimit {
    Delimit::from_bits_truncate(rng.below(32) as u8)
}

fn distance(mesh: &EditMesh, rng: &mut Rng) -> f32 {
    let (low, high) = bounds(mesh);
    (high - low).length() * rng.range(0.0, 0.2)
}

fn verts_list(mesh: &EditMesh) -> Vec<VertId> {
    selected_verts(mesh).iter().collect()
}

fn join_settings(rng: &mut Rng) -> JoinTrianglesSettings {
    JoinTrianglesSettings {
        face_threshold: angle(rng),
        shape_threshold: angle(rng),
        topology_influence: rng.range(0.0, 2.0),
        uvs: rng.flip(),
        vcols: rng.flip(),
        seam: rng.flip(),
        sharp: rng.flip(),
        materials: rng.flip(),
        deselect_joined: rng.flip(),
    }
}

fn sweep_operators() -> Vec<(&'static str, EditOperator)> {
    vec![
        ("delete", |mesh, rng| {
            let options = DeleteOptions {
                kind: rng.pick(&DELETE_TYPES),
            };
            outcome(delete(mesh, &options))
        }),
        ("delete_loose", |mesh, rng| {
            let options = DeleteLooseOptions {
                use_verts: rng.flip(),
                use_edges: rng.flip(),
                use_faces: rng.flip(),
            };
            outcome(delete_loose(mesh, &options))
        }),
        ("delete_edge_loop", |mesh, rng| {
            let options = DeleteEdgeLoopOptions {
                use_face_split: rng.flip(),
            };
            outcome(delete_edge_loop(mesh, &options))
        }),
        ("dissolve_verts", |mesh, rng| {
            let options = DissolveVertsOptions {
                use_face_split: rng.flip(),
                use_boundary_tear: rng.flip(),
            };
            outcome(dissolve_verts(mesh, &options))
        }),
        ("dissolve_verts_geometry", |mesh, rng| {
            let verts = verts_list(mesh);
            let options = DissolveVertsOptions {
                use_face_split: rng.flip(),
                use_boundary_tear: rng.flip(),
            };
            dissolve_verts_geometry(mesh, &verts, &options);
            Ok(())
        }),
        ("dissolve_edges", |mesh, rng| {
            let options = DissolveEdgesOptions {
                use_verts: rng.flip(),
                angle_threshold: angle(rng),
                use_face_split: rng.flip(),
                use_preserve_quads: rng.flip(),
            };
            outcome(dissolve_edges(mesh, &options))
        }),
        ("dissolve_edges_geometry", |mesh, rng| {
            let edges: Vec<_> = selected_edges(mesh).iter().collect();
            let options = DissolveEdgesOptions {
                use_verts: rng.flip(),
                angle_threshold: angle(rng),
                use_face_split: rng.flip(),
                use_preserve_quads: rng.flip(),
            };
            dissolve_edges_geometry(mesh, &edges, &options);
            Ok(())
        }),
        ("dissolve_faces", |mesh, rng| {
            let options = DissolveFacesOptions {
                use_verts: rng.flip(),
            };
            outcome(dissolve_faces(mesh, &options))
        }),
        ("dissolve_faces_geometry", |mesh, rng| {
            let faces: Vec<_> = selected_faces(mesh).iter().collect();
            let options = DissolveFacesOptions {
                use_verts: rng.flip(),
            };
            dissolve_faces_geometry(mesh, &faces, &options);
            Ok(())
        }),
        ("dissolve_mode", |mesh, rng| {
            let options = DissolveModeOptions {
                use_verts: rng.flip().then(|| rng.flip()),
                angle_threshold: angle(rng),
                use_preserve_quads: rng.flip(),
                use_face_split: rng.flip(),
                use_boundary_tear: rng.flip(),
            };
            outcome(dissolve_mode(mesh, &options))
        }),
        ("dissolve_limited", |mesh, rng| {
            let options = LimitedDissolveOptions {
                angle_limit: angle(rng),
                use_dissolve_boundaries: rng.flip(),
                delimit: delimit(rng),
            };
            outcome(dissolve_limited(mesh, &options))
        }),
        ("dissolve_limited_geometry", |mesh, rng| {
            let verts = verts_list(mesh);
            let edges: Vec<_> = selected_edges(mesh).iter().collect();
            dissolve_limited_geometry(mesh, &verts, &edges, angle(rng), rng.flip(), delimit(rng));
            Ok(())
        }),
        ("decimate_planar", |mesh, rng| {
            decimate_planar(mesh, angle(rng), rng.flip(), delimit(rng));
            Ok(())
        }),
        ("dissolve_degenerate", |mesh, rng| {
            let options = DissolveDegenerateOptions {
                threshold: distance(mesh, rng),
            };
            outcome(dissolve_degenerate(mesh, &options))
        }),
        ("dissolve_degenerate_geometry", |mesh, rng| {
            let edges: Vec<_> = selected_edges(mesh).iter().collect();
            let threshold = distance(mesh, rng);
            dissolve_degenerate_geometry(mesh, &edges, threshold);
            Ok(())
        }),
        ("merge", |mesh, rng| {
            let (low, high) = bounds(mesh);
            let options = MergeOptions {
                kind: rng.pick(&MERGE_TYPES),
                uvs: rng.flip(),
                cursor: low.lerp(high, rng.unit()),
            };
            outcome(merge(mesh, &options))
        }),
        ("collapse_edges", |mesh, _| outcome(collapse_edges(mesh))),
        ("point_merge", |mesh, rng| {
            let verts = verts_list(mesh);
            let target = match rng.flip() {
                true => verts.first().copied(),
                false => None,
            };
            let position = rng.flip().then(|| rng.direction());
            point_merge(mesh, &verts, position, target);
            Ok(())
        }),
        ("merge_face_data_at", |mesh, rng| {
            let verts = verts_list(mesh);
            if let Some(target) = random_vert(mesh, rng) {
                merge_face_data_at(mesh, &verts, target);
            }
            Ok(())
        }),
        ("average_face_data", |mesh, _| {
            let verts = verts_list(mesh);
            average_face_data(mesh, &verts);
            Ok(())
        }),
        ("collapse_geometry", |mesh, rng| {
            let edges: Vec<_> = selected_edges(mesh).iter().collect();
            collapse_geometry(mesh, &edges, rng.flip());
            Ok(())
        }),
        ("remove_doubles", |mesh, rng| {
            let options = RemoveDoublesOptions {
                threshold: distance(mesh, rng),
                use_centroid: rng.flip(),
                use_unselected: rng.flip(),
                use_sharp_edge_from_normals: rng.flip(),
            };
            outcome(remove_doubles(mesh, &options))
        }),
        ("find_doubles_weld", |mesh, rng| {
            let verts = verts_list(mesh);
            let keep: IdSet<VertId> = verts.iter().copied().filter(|_| rng.chance(0.2)).collect();
            let options = FindDoublesOptions {
                distance: distance(mesh, rng),
                use_connected: rng.flip(),
            };
            let targets = find_doubles(mesh, &verts, &keep, &options);
            let options = WeldOptions {
                use_centroid: rng.flip(),
                average_vert_data: rng.flip(),
            };
            outcome(weld(mesh, &targets, &options))
        }),
        ("weld_random", |mesh, rng| {
            let verts: Vec<VertId> = mesh.verts().collect();
            let mut targets = IdMap::new();
            let mut used: IdSet<VertId> = IdSet::new();
            for &vert in &verts {
                if rng.chance(0.2) && !used.contains(vert) {
                    let target = verts[rng.below(verts.len())];
                    if target != vert && !targets.contains(target) {
                        targets.insert(vert, target);
                        used.insert(target);
                    }
                }
            }
            let options = WeldOptions {
                use_centroid: rng.flip(),
                average_vert_data: rng.flip(),
            };
            outcome(weld(mesh, &targets, &options))
        }),
        ("auto_merge", |mesh, rng| {
            let moved = selected_verts(mesh);
            let options = AutoMergeOptions {
                threshold: distance(mesh, rng),
                use_centroid: rng.flip(),
            };
            outcome(auto_merge(mesh, &moved, &options))
        }),
        ("auto_merge_split", |mesh, rng| {
            let moved = selected_verts(mesh);
            let options = AutoMergeOptions {
                threshold: distance(mesh, rng),
                use_centroid: rng.flip(),
            };
            outcome(auto_merge_split(mesh, &moved, &options))
        }),
        ("intersect_edges", |mesh, rng| {
            let moved = selected_verts(mesh);
            let threshold = distance(mesh, rng);
            drop(intersect_edges(mesh, &moved, threshold, rng.flip()));
            Ok(())
        }),
        ("join_triangles", |mesh, rng| {
            let settings = join_settings(rng);
            let options = JoinTrianglesOptions {
                face_threshold: rng.flip().then_some(settings.face_threshold),
                shape_threshold: rng.flip().then_some(settings.shape_threshold),
                topology_influence: settings.topology_influence,
                uvs: settings.uvs,
                vcols: settings.vcols,
                seam: settings.seam,
                sharp: settings.sharp,
                materials: settings.materials,
                deselect_joined: settings.deselect_joined,
            };
            outcome(join_triangles(mesh, &options))
        }),
        ("join_triangles_geometry", |mesh, rng| {
            let faces: Vec<_> = selected_faces(mesh).iter().collect();
            let settings = join_settings(rng);
            drop(join_triangles_geometry(mesh, &faces, &settings));
            Ok(())
        }),
        ("unsubdivide", |mesh, rng| {
            let options = UnsubdivideOptions {
                iterations: rng.int(1, 6),
            };
            outcome(unsubdivide(mesh, &options))
        }),
        ("unsubdivide_geometry", |mesh, rng| {
            let verts = verts_list(mesh);
            unsubdivide_geometry(mesh, &verts, rng.int(1, 6));
            Ok(())
        }),
        ("decimate_unsubdivide", |mesh, rng| {
            decimate_unsubdivide(mesh, rng.int(1, 4));
            Ok(())
        }),
        ("decimate", |mesh, rng| {
            let options = DecimateOptions {
                ratio: rng.unit(),
                use_vertex_group: rng.flip(),
                vertex_group_factor: rng.range(0.0, 1000.0),
                invert_vertex_group: rng.flip(),
                use_symmetry: rng.flip(),
                symmetry_axis: rng.pick(&[Axis::X, Axis::Y, Axis::Z]),
            };
            outcome(decimate(mesh, &options))
        }),
        ("decimate_collapse", |mesh, rng| {
            let weights = rng
                .flip()
                .then(|| (0..mesh.vert_capacity()).map(|_| rng.unit()).collect());
            let collapse = Collapse {
                factor: rng.unit(),
                weights,
                weight_factor: rng.range(0.0, 10.0),
                triangulate: rng.flip(),
                symmetry: rng.flip().then(|| rng.pick(&[Axis::X, Axis::Y, Axis::Z])),
                symmetry_epsilon: rng.range(0.0, 0.01),
            };
            decimate_collapse(mesh, &collapse);
            Ok(())
        }),
        ("remove_duplicate_faces", |mesh, _| {
            let faces: Vec<_> = selected_faces(mesh).iter().collect();
            remove_duplicate_faces(mesh, &faces);
            Ok(())
        }),
        ("collapse_short_edges", |mesh, rng| {
            let edges: Vec<_> = selected_edges(mesh).iter().collect();
            let threshold = distance(mesh, rng);
            collapse_short_edges(mesh, &edges, threshold);
            Ok(())
        }),
    ]
}

#[test]
fn reduce_operators_survive_corpus_and_samples() {
    sweep_edit("reduce corpus", &corpus(), CASES, &sweep_operators());
    sweep_edit(
        "reduce samples",
        &sample_fixtures(),
        SAMPLE_CASES,
        &sweep_operators(),
    );
}

#[test]
fn reduce_operator_chains_survive() {
    let mut fixtures = corpus();
    fixtures.extend(sample_fixtures());
    sweep_chains(
        "reduce chains",
        &fixtures,
        CHAINS,
        CHAIN_LENGTH,
        &sweep_operators(),
    );
}
