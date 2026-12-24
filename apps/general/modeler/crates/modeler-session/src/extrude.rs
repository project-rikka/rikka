use glam::Vec3;
use rikka_mesh_build::{Growth, Raise, Reworked, extrude_faces};
use rikka_mesh_edit::{EdgeId, EditMesh, FaceId, SelectAction, SelectMode, VertId};
use rustc_hash::FxHashMap;

use crate::{Told, words};

pub(crate) fn picked_faces(mesh: &EditMesh) -> Vec<u32> {
    mesh.faces()
        .filter(|&face| mesh.is_face_selected(face))
        .map(FaceId::raw)
        .collect()
}

fn picked_edges(mesh: &EditMesh) -> Vec<EdgeId> {
    mesh.edges()
        .filter(|&edge| mesh.is_edge_selected(edge))
        .collect()
}

/// Takes a reworked mesh over and picks the faces that were picked before.
pub(crate) fn taken(mode: SelectMode, faces: &[u32], reworked: Reworked) -> Told<EditMesh> {
    let mut mesh = EditMesh::from_polymesh(&reworked.mesh).map_err(words)?;
    let added = reworked.added;
    let kept: Vec<bool> = {
        let mut kept = vec![false; mesh.face_count()];
        for &face in faces {
            if !added.contains(&face)
                && let Some(kept) = kept.get_mut(face as usize)
            {
                *kept = true;
            }
        }
        kept
    };
    mesh.set_select_mode(SelectMode::FACE);
    mesh.select_all(SelectAction::Deselect);
    let picked: Vec<FaceId> = mesh.faces().filter(|face| kept[face.index()]).collect();
    for face in picked {
        mesh.select_face(face, true);
    }
    if mode != SelectMode::FACE {
        mesh.convert_select_mode(SelectMode::FACE, mode);
        mesh.set_select_mode(mode);
    }
    Ok(mesh)
}

/// Grows whatever is picked: faces with walls around them, else edges into quads, else points
/// into edges. What grew out stays picked.
pub(crate) fn extrude(mesh: &EditMesh, raise: Raise, individual: bool) -> Told<EditMesh> {
    let faces = picked_faces(mesh);
    if !faces.is_empty() {
        let growth = Growth {
            individual,
            ..Growth::new(raise)
        };
        let reworked = extrude_faces(&mesh.to_polymesh(), &faces, &growth).map_err(words)?;
        return taken(mesh.select_mode(), &faces, reworked);
    }
    let mut grown = mesh.clone();
    let edges = picked_edges(mesh);
    let points: Vec<VertId> = mesh
        .verts()
        .filter(|&vert| mesh.is_vert_selected(vert))
        .collect();
    if points.is_empty() {
        return Err("nothing is picked".to_owned());
    }
    let mut raised: FxHashMap<VertId, VertId> = FxHashMap::default();
    for &point in &points {
        let offset = match raise {
            Raise::Along(offset) => offset,
            Raise::Normals(height) => mesh.vert_normal(point) * height,
        };
        let copy = grown
            .add_vert_like(mesh.position(point) + offset, point)
            .map_err(words)?;
        raised.insert(point, copy);
    }
    grown.select_all(SelectAction::Deselect);
    if edges.is_empty() {
        for point in &points {
            grown.add_edge(*point, raised[point]).map_err(words)?;
        }
    }
    let mut tops = Vec::new();
    for edge in edges {
        let face = mesh.edge_faces(edge).next();
        let [mut a, mut b] = mesh.edge_verts(edge);
        if let Some(face) = face
            && let Some(corner) = mesh.face_edge_share_loop(face, edge)
            && mesh.loop_vert(corner) == a
        {
            (a, b) = (b, a);
        }
        let ring = [a, b, raised[&b], raised[&a]];
        let made = grown.new_face(&ring);
        match face {
            Some(face) => made.example(face).create(),
            None => made.create(),
        }
        .map_err(words)?;
        tops.extend(grown.edge_between(raised[&a], raised[&b]));
    }
    for point in &points {
        grown.select_vert(raised[point], true);
    }
    for edge in tops {
        grown.select_edge(edge, true);
    }
    grown.select_mode_flush();
    grown.update_normals();
    Ok(grown)
}

/// The middle of the picked points, and their middle direction.
pub(crate) fn middle(mesh: &EditMesh) -> Option<(Vec3, Vec3)> {
    let picked = mesh.verts().filter(|&vert| mesh.is_vert_selected(vert));
    let mut count = 0;
    let (mut at, mut normal) = (Vec3::ZERO, Vec3::ZERO);
    for vert in picked {
        at += mesh.position(vert);
        normal += mesh.vert_normal(vert);
        count += 1;
    }
    let faces = mesh.faces().filter(|&face| mesh.is_face_selected(face));
    let facing: Vec3 = faces.map(|face| mesh.face_normal(face)).sum();
    if facing.length_squared() > 1e-6 {
        normal = facing;
    }
    (count > 0).then(|| (at / count as f32, normal.normalize_or(Vec3::Y)))
}
