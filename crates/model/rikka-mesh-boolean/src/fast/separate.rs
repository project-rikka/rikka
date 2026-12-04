use rikka_mesh_edit::{EdgeId, EditMesh, IdSet, VertId};

use crate::error::Result;

pub(crate) fn split_tagged_edges(mesh: &mut EditMesh, tagged: &IdSet<EdgeId>) -> Result<()> {
    let mut tagged_verts: IdSet<VertId> = IdSet::new();
    let edges: Vec<EdgeId> = mesh.edges().filter(|&edge| tagged.contains(edge)).collect();
    for &edge in &edges {
        tagged_verts.extend(mesh.edge_verts(edge));
    }
    for &edge in &edges {
        if !mesh.contains_edge(edge) {
            continue;
        }
        for vert in mesh.edge_verts(edge) {
            if !tagged_verts.remove(vert) {
                continue;
            }
            let around: Vec<EdgeId> = mesh
                .vert_edges(vert)
                .filter(|&e| tagged.contains(e))
                .collect();
            mesh.separate_vert(vert, &around, false)?;
        }
    }
    Ok(())
}
