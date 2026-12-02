use glam::Vec3;
use rikka_mesh_edit::{DeleteContext, Error, Geometry};

use crate::support::{checked, edge, face, grid, vert};

#[test]
fn create_and_cascade_kill() {
    let mut mesh = grid(2, 2);
    assert_eq!(
        (
            mesh.vert_count(),
            mesh.edge_count(),
            mesh.face_count(),
            mesh.loop_count()
        ),
        (9, 12, 4, 16)
    );
    let center = vert(4);
    assert_eq!(mesh.vert_edge_count(center), 4);
    assert_eq!(mesh.vert_face_count(center), 4);
    assert!(mesh.is_vert_manifold(center));
    mesh.kill_vert(center).expect("kill");
    checked(&mesh);
    assert_eq!(
        (mesh.vert_count(), mesh.edge_count(), mesh.face_count()),
        (8, 8, 0)
    );
    assert!(!mesh.contains_vert(center));
    let reused = mesh.add_vert(Vec3::ONE);
    assert_eq!(reused, center);
    assert_eq!(mesh.position(reused), Vec3::ONE);
}

#[test]
fn face_creation_validates_input() {
    let mut mesh = grid(1, 1);
    let corners = [vert(0), vert(1), vert(3)];
    assert!(matches!(
        mesh.add_face(&[vert(0), vert(1)]),
        Err(Error::TooFewCorners)
    ));
    assert!(matches!(
        mesh.add_face(&[vert(0), vert(0), vert(1)]),
        Err(Error::DegenerateEdge)
    ));
    assert!(matches!(
        mesh.new_face(&corners).existing_edges().create(),
        Err(Error::MissingEdge(..))
    ));
    let existing = mesh
        .new_face(&[vert(0), vert(1), vert(3), vert(2)])
        .reuse_existing()
        .create()
        .expect("reuse");
    assert_eq!(existing, face(0));
    assert_eq!(
        mesh.face_exists(&[vert(2), vert(3), vert(1), vert(0)]),
        Some(face(0))
    );
    let double = mesh
        .add_face(&[vert(0), vert(1), vert(3), vert(2)])
        .expect("double");
    assert_eq!(mesh.face_find_double(double), Some(face(0)));
    assert_eq!(mesh.edge_face_count(edge(&mesh, 0, 1)), 2);
    checked(&mesh);
    let mut dead = mesh.clone();
    dead.kill_vert(vert(0)).expect("kill");
    assert!(matches!(
        dead.add_face(&[vert(0), vert(1), vert(3)]),
        Err(Error::DeadVert(_))
    ));
}

#[test]
fn delete_contexts_follow_blender() {
    let cases = [
        (DeleteContext::Verts, (8, 8, 0)),
        (DeleteContext::Faces, (0, 0, 0)),
        (DeleteContext::OnlyFaces, (9, 12, 0)),
        (DeleteContext::EdgesFaces, (9, 8, 0)),
    ];
    for (context, counts) in cases {
        let mut mesh = grid(2, 2);
        let mut geometry = Geometry::new();
        match context {
            DeleteContext::Verts => {
                geometry.verts.insert(vert(4));
            }
            DeleteContext::EdgesFaces => {
                for pair in [[1, 4], [3, 4], [4, 5], [4, 7]] {
                    geometry.edges.insert(edge(&mesh, pair[0], pair[1]));
                }
            }
            _ => geometry.faces.extend(mesh.faces()),
        }
        mesh.delete(context, &geometry);
        checked(&mesh);
        assert_eq!(
            (mesh.vert_count(), mesh.edge_count(), mesh.face_count()),
            counts,
            "{context:?}"
        );
    }
}

#[test]
fn tessellation_updates_moved_faces() {
    let mut mesh = grid(2, 2);
    let mut tessellation = mesh.tessellate();
    assert_eq!(tessellation.triangles.len(), 8);
    mesh.set_position(vert(4), Vec3::new(1.0, 1.0, 1.0));
    tessellation.update(&mesh, [vert(4)]);
    assert_eq!(tessellation, mesh.tessellate());
    mesh.kill_face(face(0)).expect("kill");
    assert!(!tessellation.is_current(&mesh));
    tessellation.update(&mesh, []);
    assert_eq!(tessellation.triangles.len(), 6);
    assert!(tessellation.face_triangles(face(0)).is_empty());
}

#[test]
fn normals_follow_blender_weighting() {
    let mut mesh = grid(1, 1);
    mesh.update_normals();
    assert_eq!(mesh.face_normal(face(0)), Vec3::Z);
    assert_eq!(mesh.vert_normal(vert(0)), Vec3::Z);
    let lonely = mesh.add_vert(Vec3::new(0.0, 3.0, 4.0));
    mesh.update_normals_around([lonely]);
    assert_eq!(mesh.vert_normal(lonely), Vec3::new(0.0, 0.6, 0.8));
    assert!((mesh.face_area(face(0)) - 1.0).abs() < 1.0e-6);
    assert_eq!(mesh.face_center_median(face(0)), Vec3::new(0.5, 0.5, 0.0));
}

#[test]
fn split_face_n_inserts_path_verts() {
    let mut mesh = grid(1, 1);
    let a = mesh.face_vert_share_loop(face(0), vert(0)).expect("corner");
    let b = mesh.face_vert_share_loop(face(0), vert(3)).expect("corner");
    let split = mesh
        .split_face_n(
            face(0),
            a,
            b,
            &[Vec3::new(0.4, 0.4, 0.0), Vec3::new(0.6, 0.6, 0.0)],
            None,
        )
        .expect("split");
    checked(&mesh);
    assert_eq!(split.verts.len(), 2);
    assert_eq!(mesh.face_count(), 2);
    assert_eq!(mesh.face_len(face(0)) + mesh.face_len(split.face), 10);
    let connected = mesh.connect_verts(vert(1), split.verts[0]);
    assert!(connected.is_ok());
    checked(&mesh);
}
