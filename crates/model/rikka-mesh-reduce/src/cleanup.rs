use rikka_mesh_edit::{EditMesh, FaceId};

pub fn remove_duplicate_faces(mesh: &mut EditMesh, faces: &[FaceId]) -> usize {
    let mut removed = 0;
    for &face in faces {
        if !mesh.contains_face(face) {
            continue;
        }
        if mesh.face_find_double(face).is_some() && mesh.kill_face(face).is_ok() {
            removed += 1;
        }
    }
    removed
}
