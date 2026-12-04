use glam::{Mat4, Vec3};
use rikka_mesh_edit::{SelectMode, SimilarFace, SimilarValue};

use crate::support::{build, face};

#[test]
fn similar_faces_compare_in_world_space() {
    let mut reference = build(
        &[
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
        ],
        &[&[0, 1, 2, 3]],
        &[],
    );
    reference.select_face(face(0), true);
    let scale = Mat4::from_scale(Vec3::splat(2.0));
    let values = reference.selected_similar_face_values(SimilarFace::Area, &scale);
    assert_eq!(values, [SimilarValue::Scalar(4.0)]);
    let mut target = build(
        &[
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [3.0, 0.0, 0.0],
            [5.0, 0.0, 0.0],
            [5.0, 2.0, 0.0],
            [3.0, 2.0, 0.0],
        ],
        &[&[0, 1, 2, 3], &[4, 5, 6, 7]],
        &[],
    );
    target.set_select_mode(SelectMode::FACE);
    let changed = target.select_similar_faces_matching(
        SimilarFace::Area,
        rikka_mesh_edit::Compare::Equal,
        0.0,
        &values,
        &Mat4::IDENTITY,
    );
    assert!(changed);
    assert!(!target.is_face_selected(face(0)));
    assert!(target.is_face_selected(face(1)));
}
