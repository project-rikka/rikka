use glam::Vec3;
use rikka_mesh_build::{
    Filling, Growth, Raise, extrude_faces, extrude_rim, fill, inset_faces, loop_cut, rims,
};
use rikka_polymesh::{Domain, EdgeKind, FACE_ID, POINT_ID, Polymesh};

use crate::support::{assert_solid, assert_sound, count, grid, ids};

#[test]
fn raised_faces_keep_their_ids_and_the_ground_stays() {
    let mesh = grid(3, 3);
    let grown = extrude_faces(&mesh, &[4], &Growth::new(Raise::Normals(0.5))).expect("a block");
    assert_sound(&grown.mesh);
    assert_eq!(grown.mesh.face_count(), 13);
    assert_eq!(grown.added.len(), 4);
    let faces = ids(&grown.mesh, FACE_ID, Domain::Face);
    assert_eq!(faces[..9], (1..=9).collect::<Vec<u32>>());
    assert!(faces[9..].iter().all(|id| *id == 0));
    let top = faces.iter().position(|id| *id == 5).expect("the top");
    assert!(
        grown
            .mesh
            .face_verts(top)
            .iter()
            .all(|&point| (grown.mesh.positions[point as usize].y - 0.5).abs() < 1e-6)
    );
    let points = ids(&grown.mesh, POINT_ID, Domain::Point);
    assert_eq!(points.iter().filter(|id| **id == 0).count(), 4);
}

#[test]
fn an_inset_leaves_an_even_border() {
    let inset = inset_faces(&grid(3, 3), &[0, 1, 3, 4], 0.25, 0.0, false).expect("an inset");
    assert_sound(&inset.mesh);
    assert_eq!(inset.added.len(), 8);
    let inner = Vec3::new(0.25, 0.0, -0.25);
    assert!(
        inset
            .mesh
            .positions
            .iter()
            .any(|point| point.distance(inner) < 1e-5)
    );
}

#[test]
fn a_rim_grows_outwards_and_its_hole_can_be_filled() {
    let mesh = grid(2, 2);
    let rim = rims(&mesh).remove(0);
    let growth = Growth {
        steps: 2,
        ..Growth::new(Raise::Along(Vec3::new(0.0, -1.0, 0.0)))
    };
    let grown = extrude_rim(&mesh, &rim, &growth).expect("a skirt").mesh;
    assert_sound(&grown);
    let rim = rims(&grown).remove(0);
    let closed = fill(&grown, &rim, Filling::Grid).expect("a floor").mesh;
    assert_solid(&closed);
}

#[test]
fn a_loop_cut_crosses_the_whole_row() {
    let mesh = grid(4, 2);
    let edge = (0..mesh.edge_count())
        .find(|&edge| {
            let [a, b] = mesh.edges[edge].map(|point| mesh.positions[point as usize]);
            a.x == b.x && a.x == 0.0 && a.z.max(b.z) == 0.0
        })
        .expect("an edge across the first row");
    let cut = loop_cut(&mesh, edge, &[0.25, 0.5]).expect("a cut");
    assert_sound(&cut.mesh);
    assert_eq!(cut.mesh.face_count(), 4 * 2 + 4 * 2);
    assert_eq!(cut.mesh.point_count(), 15 + 5 * 2);
}

#[test]
fn a_loop_cut_that_meets_itself_leaves_no_gap() {
    let points = [
        [0.0, 0.0],
        [1.0, 0.0],
        [1.0, 1.0],
        [0.0, 1.0],
        [3.0, 0.0],
        [2.0, 1.0],
        [3.0, 3.0],
        [2.0, 2.0],
    ]
    .map(|[x, z]: [f32; 2]| Vec3::new(x, 0.0, -z));
    let faces = [[0, 1, 2, 3], [1, 4, 5, 2], [4, 6, 7, 5], [6, 3, 2, 7]];
    let bow = Polymesh::from_polygons(points.to_vec(), faces);
    let border = count(&bow, EdgeKind::Boundary);
    let edge = (0..bow.edge_count())
        .find(|&edge| bow.edges[edge].contains(&0) && bow.edges[edge].contains(&3))
        .expect("the edge the cut starts at");
    let cut = loop_cut(&bow, edge, &[0.5]).expect("a cut").mesh;
    assert_sound(&cut);
    assert_eq!(count(&cut, EdgeKind::Boundary), border + 1);
}
