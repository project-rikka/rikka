use std::time::Instant;

use glam::Vec3;
use rikka_mesh_edit::{EditMesh, VertId};
use rikka_polymesh::Polymesh;

#[test]
fn million_quad_grid_converts_and_updates_normals() {
    const SIDE: usize = 1000;
    let positions: Vec<Vec3> = (0..=SIDE)
        .flat_map(|row| (0..=SIDE).map(move |column| Vec3::new(column as f32, row as f32, 0.0)))
        .collect();
    let at = |column: usize, row: usize| (row * (SIDE + 1) + column) as u32;
    let polygons = (0..SIDE).flat_map(|row| {
        (0..SIDE).map(move |column| {
            [
                at(column, row),
                at(column + 1, row),
                at(column + 1, row + 1),
                at(column, row + 1),
            ]
        })
    });
    let mesh = Polymesh::from_polygons(positions, polygons);
    let started = Instant::now();
    let mut edit = EditMesh::from_polymesh(&mesh).expect("convert");
    let converted = started.elapsed();
    assert_eq!(edit.face_count(), SIDE * SIDE);
    let started = Instant::now();
    edit.update_normals();
    let normals = started.elapsed();
    assert_eq!(edit.vert_normal(VertId::new(12345)), Vec3::Z);
    let started = Instant::now();
    let moved: Vec<VertId> = (0..1000).map(|index| VertId::new(index * 997)).collect();
    for &vert in &moved {
        edit.set_position(vert, edit.position(vert) + Vec3::Z * 0.1);
    }
    edit.update_normals_around(moved.iter().copied());
    let partial = started.elapsed();
    let started = Instant::now();
    let tessellation = edit.tessellate();
    let tessellated = started.elapsed();
    assert_eq!(tessellation.triangles.len(), 2 * SIDE * SIDE);
    let started = Instant::now();
    let back = edit.to_polymesh();
    let written = started.elapsed();
    assert_eq!(back.face_count(), SIDE * SIDE);
    eprintln!(
        "1M quads: from_polymesh {converted:?}, update_normals {normals:?}, partial {partial:?}, tessellate {tessellated:?}, to_polymesh {written:?}"
    );
}
