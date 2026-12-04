use rikka_mesh_edit::{DeleteContext, EditMesh, Geometry};

use crate::common::{
    Counts, Removed, any_edge_selected, any_face_selected, any_vert_selected, selected_edges,
    selected_faces, selected_verts,
};
use crate::error::Result;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DeleteType {
    #[default]
    Verts,
    Edges,
    Faces,
    EdgesFaces,
    OnlyFaces,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct DeleteOptions {
    pub kind: DeleteType,
}

pub fn delete(mesh: &mut EditMesh, options: &DeleteOptions) -> Result<Removed> {
    let counts = Counts::new(mesh);
    let mut geometry = Geometry::new();
    let context = match options.kind {
        DeleteType::Verts => {
            geometry.verts.extend(selected_verts(mesh));
            DeleteContext::Verts
        }
        DeleteType::Edges => {
            geometry.edges.extend(selected_edges(mesh));
            DeleteContext::Edges
        }
        DeleteType::Faces => {
            geometry.faces.extend(selected_faces(mesh));
            DeleteContext::Faces
        }
        DeleteType::EdgesFaces => {
            geometry.edges.extend(selected_edges(mesh));
            geometry.faces.extend(selected_faces(mesh));
            DeleteContext::EdgesFaces
        }
        DeleteType::OnlyFaces => {
            geometry.faces.extend(selected_faces(mesh));
            DeleteContext::OnlyFaces
        }
    };
    let selected = match options.kind {
        DeleteType::Verts => any_vert_selected(mesh),
        DeleteType::Edges => any_edge_selected(mesh),
        DeleteType::Faces | DeleteType::OnlyFaces => any_face_selected(mesh),
        DeleteType::EdgesFaces => any_edge_selected(mesh) || any_face_selected(mesh),
    };
    if !selected {
        return Ok(counts.removed(mesh));
    }
    mesh.delete(context, &geometry);
    mesh.deselect_all();
    mesh.update_normals();
    Ok(counts.removed(mesh))
}
