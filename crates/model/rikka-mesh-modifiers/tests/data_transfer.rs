use glam::{Vec2, Vec3, Vec4};
use rikka_mesh_modifiers::{
    DataTransfer, EdgeData, EdgeMapping, FaceData, FaceMapping, MixMode, ObjectRef, VertexData,
    VertexMapping,
};
use rikka_polymesh::{Domain, Polymesh};

use crate::compare::MeshData;
use crate::support::{
    Probe, Scene, assert_floats, assert_groups, build, grid, oracle, placement, run_in,
};

const FINE_EDGES: &[[u32; 2]] = &[
    [0, 4],
    [0, 1],
    [1, 5],
    [4, 5],
    [1, 2],
    [2, 6],
    [5, 6],
    [2, 3],
    [3, 7],
    [6, 7],
    [4, 8],
    [5, 9],
    [8, 9],
    [6, 10],
    [9, 10],
    [7, 11],
    [10, 11],
    [8, 12],
    [9, 13],
    [12, 13],
    [10, 14],
    [13, 14],
    [11, 15],
    [14, 15],
];

fn source() -> Polymesh {
    let positions = (0..16)
        .map(|index| {
            let (x, y) = ((index % 4) as f32, (index / 4) as f32);
            Vec3::new(
                x / 3.0 * 1.2 - 0.1,
                y / 3.0 * 1.2 - 0.1,
                0.05 * x - 0.03 * y,
            )
        })
        .collect();
    let faces: Vec<Vec<u32>> = (0..9)
        .map(|index| {
            let (x, y) = (index % 3, index / 3);
            vec![
                y * 4 + x,
                y * 4 + x + 1,
                (y + 1) * 4 + x + 1,
                (y + 1) * 4 + x,
            ]
        })
        .collect();
    let mut mesh = build(positions, FINE_EDGES, &faces);
    let a = mesh.vertex_groups.add("A");
    let b = mesh.vertex_groups.add("B");
    mesh.vertex_groups.ensure_weights(16);
    for point in 0..16 {
        mesh.vertex_groups.set_weight(point, a, point as f32 / 15.0);
        if point % 3 == 0 {
            mesh.vertex_groups
                .set_weight(point, b, 1.0 - point as f32 / 15.0);
        }
    }
    let uvs = mesh
        .corner_verts
        .iter()
        .map(|&point| {
            let position = mesh.positions[point as usize];
            Vec2::new(position.x * 0.7 + 0.05, position.y * 0.6 - 0.1)
        })
        .collect();
    mesh.add_uv_map("UVMap", uvs);
    mesh.uv_maps.set_active("UVMap");
    for (edge, sharp) in mesh.sharp_edges_mut().iter_mut().enumerate() {
        *sharp = edge % 3 == 0;
    }
    for (edge, weight) in mesh.edge_bevel_weights_mut().iter_mut().enumerate() {
        *weight = (edge % 5) as f32 / 4.0;
    }
    for (face, sharp) in mesh.sharp_faces_mut().iter_mut().enumerate() {
        *sharp = face % 2 == 0;
    }
    let colors = (0..16)
        .map(|point| {
            let t = point as f32 / 15.0;
            Vec4::new(t, 1.0 - t, 0.5, 1.0)
        })
        .collect();
    mesh.add_color_attribute("Col", Domain::Point, colors);
    mesh
}

fn destination() -> Polymesh {
    let mut mesh = grid();
    mesh.vertex_groups.add("A");
    mesh.vertex_groups.add("B");
    mesh.add_uv_map("UVMap", vec![Vec2::ZERO; mesh.corner_count()]);
    mesh.uv_maps.set_active("UVMap");
    mesh.sharp_edges_mut();
    mesh.edge_bevel_weights_mut();
    mesh.sharp_faces_mut();
    mesh.add_color_attribute("Col", Domain::Point, vec![Vec4::new(0.2, 0.2, 0.2, 1.0); 9]);
    mesh
}

fn scene_of(source: Polymesh) -> Scene {
    Scene {
        matrix: placement([0.0, 0.0, 0.1], [0.0; 3], [1.0; 3]),
        ..Scene::default()
    }
    .with_object(
        placement([0.05, -0.02, 0.01], [0.0, 0.0, 0.05], [1.0; 3]),
        Some(source),
    )
}

fn transfer() -> DataTransfer {
    DataTransfer {
        object: Some(ObjectRef::new(0)),
        ..DataTransfer::default()
    }
}

fn vertex(data: VertexData, mapping: VertexMapping) -> DataTransfer {
    DataTransfer {
        use_vert_data: true,
        data_types_verts: data,
        vert_mapping: mapping,
        ..transfer()
    }
}

fn edge(mapping: EdgeMapping) -> DataTransfer {
    DataTransfer {
        use_edge_data: true,
        data_types_edges: EdgeData::SHARP | EdgeData::BEVEL_WEIGHT,
        edge_mapping: mapping,
        ..transfer()
    }
}

fn face(mapping: FaceMapping) -> DataTransfer {
    DataTransfer {
        use_poly_data: true,
        data_types_polys: FaceData::SMOOTH,
        poly_mapping: mapping,
        ..transfer()
    }
}

#[test]
fn vertex_groups_transfer_like_blender() {
    let cases: [(DataTransfer, &str); 2] = [
        (
            vertex(VertexData::VERTEX_GROUPS, VertexMapping::Nearest),
            "DT_GROUPS_NEAREST",
        ),
        (
            DataTransfer {
                mix_mode: MixMode::Mix,
                mix_factor: 0.5,
                ..vertex(
                    VertexData::VERTEX_GROUPS,
                    VertexMapping::FaceInterpolatedNearest,
                )
            },
            "DT_GROUPS_INTERP_MIX",
        ),
    ];
    for (transfer, name) in cases {
        let probe: Probe = oracle("scene", name);
        let mesh = run_in(&destination(), transfer, &scene_of(source())).mesh;
        assert_groups(&mesh, &probe.groups);
    }
}

#[test]
fn edge_normal_projection_matches_blender() {
    let mut tilted = oracle::<MeshData>("transfer", "DT_TILTED_DEST").build(&[]);
    tilted.sharp_edges_mut();
    tilted.edge_bevel_weights_mut();
    let mut flat = grid();
    flat.sharp_edges_mut();
    flat.edge_bevel_weights_mut();
    let cases: [(&Polymesh, f32, &str, &str); 2] = [
        (
            &flat,
            0.0,
            "DT_EDGE_VNORPROJ_0_SHARP",
            "DT_EDGE_VNORPROJ_0_BEVEL",
        ),
        (
            &tilted,
            0.2,
            "DT_EDGE_VNORPROJ_TILTED_SHARP",
            "DT_EDGE_VNORPROJ_TILTED_BEVEL",
        ),
    ];
    let scene = scene_of(oracle::<MeshData>("transfer", "DT_SOURCE").build(&[]));
    for (destination, radius, sharp, bevel) in cases {
        let transfer = DataTransfer {
            ray_radius: radius,
            ..edge(EdgeMapping::EdgeInterpolatedNormalProjected)
        };
        let mesh = run_in(destination, transfer, &scene).mesh;
        let sharp: Vec<bool> = oracle("transfer", sharp);
        let bevel: Vec<f32> = oracle("transfer", bevel);
        assert_eq!(
            mesh.sharp_edges().expect("sharp edges exist"),
            sharp,
            "radius {radius}"
        );
        assert_floats(
            mesh.edge_bevel_weights().expect("bevel weights exist"),
            &bevel,
        );
    }
}

#[test]
fn self_overlapping_face_projection_finishes_like_blender() {
    let mut destination = build(
        vec![
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(2.0, 0.5, 0.3),
        ],
        &[
            [3, 0],
            [0, 1],
            [1, 2],
            [2, 3],
            [0, 2],
            [1, 3],
            [1, 4],
            [4, 2],
        ],
        &[&[0, 1, 2, 3][..], &[0, 2, 1, 3], &[1, 4, 2]],
    );
    destination.sharp_faces_mut().fill(true);
    let mut source = Polymesh::from_polygons(
        (0..16)
            .map(|index| Vec3::new((index % 4) as f32 - 1.5, (index / 4) as f32 - 1.5, 0.0))
            .collect(),
        (0..3u32).flat_map(|row| {
            (0..3u32).map(move |column| {
                let a = row * 4 + column;
                [a, a + 1, a + 5, a + 4]
            })
        }),
    );
    source.sharp_faces_mut().fill(false);
    let scene = Scene::default().with_object(placement([0.0; 3], [0.0; 3], [1.0; 3]), Some(source));
    let transfer = DataTransfer {
        ray_radius: 0.005606258,
        ..face(FaceMapping::FaceInterpolatedNormalProjected)
    };
    let mesh = run_in(&destination, transfer, &scene).mesh;
    assert_eq!(
        mesh.sharp_faces().expect("sharp faces exist"),
        &[false, true, false]
    );
}
