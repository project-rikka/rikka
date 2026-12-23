use rikka_model_core::glam::Vec3;
use rikka_polymesh::{Domain, ElementId, FACE_ID, MergeData, POINT_ID};
use rikka_rk3d::{Lineage, Mesh, compare_surfaces};

use crate::support::{part, sample, strip};

fn torso() -> Mesh {
    sample().part(&part("body/torso")).unwrap().mesh.clone()
}

fn is_sound(mesh: &Mesh) {
    let mut document = sample();
    document.part_mut(&part("body/torso")).unwrap().mesh = mesh.clone();
    let report = document.validate();
    let broken = report.of(rikka_rk3d::Problem::BrokenMesh);
    assert!(broken.is_none(), "{broken:?}");
}

#[test]
fn untouched_mesh_returns_bit_for_bit() {
    let mesh = torso();
    assert_eq!(mesh.with_edits(&mesh.to_polymesh()).unwrap(), mesh);
}

#[test]
fn moved_point_changes_only_itself() {
    let mesh = torso();
    let mut polymesh = mesh.to_polymesh();
    polymesh.positions[5] += Vec3::Y;
    let edited = mesh.with_edits(&polymesh).unwrap();
    is_sound(&edited);
    assert_eq!(edited.points, mesh.points);
    assert_eq!(edited.weights, mesh.weights);
    assert_eq!(edited.positions[5], mesh.positions[5] + Vec3::Y);
}

#[test]
fn splitting_and_deleting_never_reuse_ids() {
    let mesh = torso();
    let mut polymesh = mesh.to_polymesh();
    let points = polymesh.point_count() as u32;
    let first = polymesh.push_interpolated(Domain::Point, &[(0, 0.5), (1, 0.5)]);
    polymesh.push_copy(Domain::Point, 2);
    let mut keep = vec![true; points as usize + 2];
    keep[points as usize - 1] = false;
    polymesh.retain_points(&keep);
    let edited = mesh.with_edits(&polymesh).unwrap();
    is_sound(&edited);
    assert_eq!(first, points as usize);
    let removed = mesh.points[points as usize - 1];
    assert!(edited.point_index(removed).is_none());
    assert_eq!(
        edited.points[edited.point_count() - 2..],
        [points + 1, points + 2]
    );
    assert_eq!(edited.next_point_id, points + 3);
}

#[test]
fn merged_points_keep_the_id_of_their_target() {
    let mesh = torso();
    let mut polymesh = mesh.to_polymesh();
    let mut targets: Vec<u32> = (0..polymesh.point_count() as u32).collect();
    targets[4] = 5;
    for data in [MergeData::Mix, MergeData::KeepTarget] {
        let mut merged = polymesh.clone();
        merged.merge_points(&targets, data);
        let edited = mesh.with_edits(&merged).unwrap();
        is_sound(&edited);
        assert!(edited.point_index(5).is_none());
        assert!(edited.point_index(6).is_some());
        assert_eq!(edited.next_point_id, mesh.next_point_id);
    }
    polymesh.attributes.remove(FACE_ID);
    assert!(mesh.with_edits(&polymesh).is_err());
}

#[test]
fn copies_get_ids_of_their_own() {
    let mesh = strip(1, 2, 1);
    let polymesh = mesh.to_polymesh();
    let mut doubled = polymesh.clone();
    doubled.append(&polymesh);
    let ids = doubled
        .attributes
        .values::<ElementId>(POINT_ID, Domain::Point)
        .unwrap();
    assert!(ids[polymesh.point_count()..].iter().all(|id| !id.is_some()));
    let edited = mesh.with_edits(&doubled).unwrap();
    assert_eq!(edited.point_count(), mesh.point_count() * 2);
    assert_eq!(edited.points[..mesh.point_count()], mesh.points[..]);
}

#[test]
fn rebuilt_mesh_adopts_matching_ids() {
    let mesh = torso();
    let mut polymesh = mesh.to_polymesh();
    let reversed: Vec<u32> = (0..polymesh.point_count() as u32).rev().collect();
    polymesh.gather(Domain::Point, &reversed);
    let count = reversed.len() as u32;
    for point in &mut polymesh.corner_verts {
        *point = count - 1 - *point;
    }
    for edge in &mut polymesh.edges {
        *edge = edge.map(|point| count - 1 - point);
    }
    polymesh.positions[0] += Vec3::Y * 0.5;
    let mut rebuilt = Mesh::from_polymesh(&polymesh, Lineage([99; 16]));
    let difference = compare_surfaces(&mesh, &rebuilt);
    assert!(
        (difference.max_distance - 0.5).abs() < 0.5,
        "{difference:?}"
    );
    assert!(difference.max_distance > 0.0);

    let adopted = rebuilt.adopt_ids(&mesh, 1e-5);
    assert_eq!(adopted.faces, mesh.face_count() - 1);
    assert_eq!(adopted.points, mesh.point_count() - 1);
    assert_eq!(rebuilt.lineage, mesh.lineage);
    assert_eq!(rebuilt.next_point_id, mesh.next_point_id + 1);
    for (&id, &position) in rebuilt.points.iter().zip(rebuilt.positions.iter()) {
        if let Some(index) = mesh.point_index(id) {
            assert_eq!(mesh.positions[index], position);
        }
    }
}

#[test]
fn equal_surfaces_do_not_differ() {
    let mesh = torso();
    let difference = compare_surfaces(&mesh, &mesh.separated(Lineage([8; 16])));
    assert!(difference.max_distance < 1e-6);
    assert!(difference.max_weight_shift < 1e-5);
    assert!(difference.uvs.values().all(|shift| *shift < 1e-5));
}
