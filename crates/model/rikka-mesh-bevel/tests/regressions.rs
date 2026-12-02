use rikka_mesh_bevel::{BevelOptions, Intersection, OuterMiter, WidthType, bevel_selected};
use rikka_mesh_edit::{EditMesh, SelectAction, SelectMode};

#[test]
fn huge_width_beside_short_edge_stays_finite() {
    let points = [
        [-12.006182, -43.443996, -0.8760767],
        [-12.006127, -43.44401, -0.8760096],
        [-12.005862, -43.44409, -0.8756605],
        [12.036528, 46.325752, 0.94627815],
        [12.036521, 46.325706, 0.9462504],
        [7.044257, 30.520979, 1.0899296],
        [7.348343, 30.820797, 0.9591608],
        [12.036495, 46.325596, 0.94625646],
        [7.1124954, 30.965792, 1.1301138],
    ];
    let faces: [[usize; 4]; 4] = [[3, 6, 8, 7], [7, 8, 5, 4], [0, 3, 7, 1], [1, 7, 4, 2]];
    let mut mesh = EditMesh::new();
    let verts: Vec<_> = points
        .iter()
        .map(|&point| mesh.add_vert(glam::Vec3::from_array(point)))
        .collect();
    for face in faces {
        let corners: Vec<_> = face.iter().map(|&index| verts[index]).collect();
        mesh.add_face(&corners).expect("fixture face");
    }
    mesh.update_normals();
    mesh.set_select_mode(SelectMode::EDGE);
    mesh.select_all(SelectAction::Select);
    let options = BevelOptions {
        width_type: WidthType::Width,
        width: 46.897804,
        profile_shape: 0.8618358,
        miter_outer: OuterMiter::Arc,
        intersection: Intersection::Cutoff,
        ..BevelOptions::default()
    };
    bevel_selected(&mut mesh, &options).expect("bevel");
    mesh.validate().expect("a valid mesh");
    assert!(
        mesh.to_polymesh()
            .positions
            .iter()
            .all(|position| position.is_finite())
    );
}
