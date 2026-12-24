use glam::Vec3;
use rikka_polymesh::{Domain, EdgeKind, ElementId, FACE_ID, POINT_ID, Polymesh, Values};

pub(crate) fn grid(columns: u32, rows: u32) -> Polymesh {
    let positions = (0..=rows)
        .flat_map(|row| {
            (0..=columns).map(move |column| Vec3::new(column as f32, 0.0, -(row as f32)))
        })
        .collect();
    let at = |row: u32, column: u32| row * (columns + 1) + column;
    let polygons = (0..rows).flat_map(|row| {
        (0..columns).map(move |column| {
            [
                at(row, column),
                at(row, column + 1),
                at(row + 1, column + 1),
                at(row + 1, column),
            ]
        })
    });
    identified(Polymesh::from_polygons(positions, polygons))
}

pub(crate) fn identified(mut mesh: Polymesh) -> Polymesh {
    let ids = |count: usize| Values::Id((1..=count as u32).map(ElementId).collect());
    let (points, faces) = (mesh.point_count(), mesh.face_count());
    for (name, domain, count) in [
        (POINT_ID, Domain::Point, points),
        (FACE_ID, Domain::Face, faces),
    ] {
        mesh.attributes
            .insert(rikka_polymesh::Attribute::new(name, domain, ids(count)));
    }
    mesh
}

pub(crate) fn ids(mesh: &Polymesh, name: &str, domain: Domain) -> Vec<u32> {
    mesh.attributes
        .values::<ElementId>(name, domain)
        .expect("ids")
        .iter()
        .map(|id| id.0)
        .collect()
}

pub(crate) fn count(mesh: &Polymesh, kind: EdgeKind) -> usize {
    mesh.edge_kinds()
        .into_iter()
        .filter(|found| *found == kind)
        .count()
}

#[track_caller]
pub(crate) fn assert_sound(mesh: &Polymesh) {
    mesh.validate().expect("a valid mesh");
    assert_eq!(count(mesh, EdgeKind::NonManifold), 0);
    assert_eq!(count(mesh, EdgeKind::Loose), 0);
    let orientation = mesh.orientation();
    assert!(!orientation.inconsistent_edges.contains(&true));
}

#[track_caller]
pub(crate) fn assert_solid(mesh: &Polymesh) {
    assert_sound(mesh);
    assert_eq!(count(mesh, EdgeKind::Boundary), 0, "open rims");
    assert!(
        !mesh.orientation().flipped.contains(&true),
        "faces look inwards"
    );
}
