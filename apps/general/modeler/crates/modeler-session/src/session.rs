use glam::Vec3;
use rikka_mesh_edit::{EditMesh, Element, SelectAction, SelectMode, WalkDelimit};
use rikka_polymesh::{Domain, ElementId, FACE_ID, POINT_ID, Polymesh};
use rikka_rk3d::{Document, Mesh, PartRef};
use rustc_hash::FxHashSet;

use crate::extrude::middle;
use crate::lay;
use crate::layout::Layout;
use crate::operation::{Operation, run};
use crate::{Told, words};

/// Where someone picks and moves things: on the model, or on its UV map laid out flat.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Ground {
    #[default]
    Model,
    Layout,
}

/// The mesh, and its UV map when that is laid out.
#[derive(Clone, Debug)]
pub(crate) struct State {
    pub(crate) mesh: EditMesh,
    pub(crate) layout: Option<Layout>,
}

#[derive(Clone, Debug)]
struct Last {
    start: State,
    operation: Operation,
}

/// The mesh of a part while someone edits it.
#[derive(Clone, Debug)]
pub struct Session {
    place: PartRef,
    state: State,
    /// The UV map to lay out, the first one unless named.
    uv: Option<String>,
    lays_out: bool,
    last: Option<Last>,
}

fn mesh_of(document: &Document, place: &PartRef) -> Told<EditMesh> {
    let part = document
        .part(place)
        .ok_or_else(|| format!("there is no part {place}"))?;
    let mut mesh = EditMesh::from_polymesh(&part.edited_mesh().to_polymesh()).map_err(words)?;
    mesh.update_normals();
    Ok(mesh)
}

impl Session {
    /// Starts on a part, on its cage when it has modifiers. Nothing is picked.
    pub fn new(document: &Document, place: &PartRef, mode: SelectMode) -> Told<Session> {
        let mut mesh = mesh_of(document, place)?;
        mesh.set_select_mode(mode);
        Ok(Session {
            place: place.clone(),
            state: State { mesh, layout: None },
            uv: None,
            lays_out: false,
            last: None,
        })
    }

    /// Lays a UV map out, the first one unless named, or puts the layout away.
    pub fn lay_out(&mut self, lays_out: bool, uv: Option<String>) {
        (self.lays_out, self.uv) = (lays_out, uv);
        self.state.layout = self.laid_out(&self.state.mesh);
    }

    fn uv(&self, mesh: &EditMesh) -> Option<String> {
        let maps = &mesh.uv_maps().names;
        let wanted = self.uv.as_ref().filter(|uv| maps.contains(uv));
        wanted.or(maps.first()).cloned()
    }

    fn laid_out(&self, mesh: &EditMesh) -> Option<Layout> {
        let uv = self.lays_out.then(|| self.uv(mesh)).flatten()?;
        Layout::new(mesh, &uv)
    }

    /// The UV map that is laid out.
    #[must_use]
    pub fn layout(&self) -> Option<&Layout> {
        self.state.layout.as_ref()
    }

    /// How stretched every face lies in the layout, from 1. Infinite for faces that lie the
    /// wrong way round or take no room.
    #[must_use]
    pub fn stretches(&self) -> Vec<f32> {
        let stretches = |layout: &Layout| {
            let whole = self.state.mesh.to_polymesh();
            rikka_uv_unwrap::stretches(&whole, &layout.uvs())
        };
        self.layout().map(stretches).unwrap_or_default()
    }

    /// The mesh of a ground.
    #[must_use]
    pub fn seen(&self, ground: Ground) -> Option<&EditMesh> {
        match ground {
            Ground::Model => Some(&self.state.mesh),
            Ground::Layout => self.layout().map(Layout::mesh),
        }
    }

    #[must_use]
    pub fn place(&self) -> &PartRef {
        &self.place
    }

    #[must_use]
    pub fn mesh(&self) -> &EditMesh {
        &self.state.mesh
    }

    /// The mesh to put into the document.
    #[must_use]
    pub fn result(&self) -> Polymesh {
        self.state.mesh.to_polymesh()
    }

    /// The last operation, while its values can still be changed.
    #[must_use]
    pub fn last(&self) -> Option<&Operation> {
        self.last.as_ref().map(|last| &last.operation)
    }

    /// The middle of what is picked on a ground and the direction it faces.
    #[must_use]
    pub fn middle(&self, ground: Ground) -> Option<(Vec3, Vec3)> {
        middle(self.seen(ground)?)
    }

    fn changed(&self, start: &State, operation: &Operation) -> Told<State> {
        if let Operation::Lay(lay) = operation {
            let mut made = lay::run(start, self.uv(&start.mesh).as_deref(), lay)?;
            made.layout = made.layout.filter(|_| self.lays_out);
            return Ok(made);
        }
        let mesh = run(&start.mesh, operation)?;
        let layout = match operation {
            Operation::Transform(_) => start.layout.clone(),
            _ => self.laid_out(&mesh),
        };
        Ok(State { mesh, layout })
    }

    /// Runs an operation on what is picked. The mesh stays as it was when that fails.
    pub fn run(&mut self, operation: Operation) -> Told<()> {
        let made = self.changed(&self.state, &operation)?;
        let start = std::mem::replace(&mut self.state, made);
        self.last = Some(Last { start, operation });
        Ok(())
    }

    /// Runs the last operation again with other values, from the mesh as it was before it.
    pub fn adjust(&mut self, operation: Operation) -> Told<()> {
        let last = self.last.as_ref().ok_or("there is nothing to adjust")?;
        self.state = self.changed(&last.start, &operation)?;
        if let Some(last) = &mut self.last {
            last.operation = operation;
        }
        Ok(())
    }

    /// Goes back to before the last operation.
    pub fn cancel(&mut self) {
        if let Some(last) = self.last.take() {
            self.state = last.start;
        }
    }

    /// Changes what is picked on a ground, and on the other one with it. The last operation can no
    /// longer be adjusted then.
    pub fn select(&mut self, ground: Ground, change: impl FnOnce(&mut EditMesh)) {
        self.last = None;
        let State { mesh, layout } = &mut self.state;
        match (ground, layout) {
            (Ground::Model, None) => change(mesh),
            (Ground::Model, Some(layout)) => {
                let hidden = mesh
                    .faces()
                    .filter(|&face| mesh.is_face_hidden(face))
                    .count();
                change(mesh);
                let now = mesh
                    .faces()
                    .filter(|&face| mesh.is_face_hidden(face))
                    .count();
                match hidden == now {
                    true => layout.pick_like(mesh),
                    false => self.state.layout = self.laid_out(&self.state.mesh),
                }
            }
            (Ground::Layout, Some(layout)) => {
                change(layout.mesh_mut());
                layout.give_picks(mesh);
            }
            (Ground::Layout, None) => {}
        }
    }

    /// Picks an element, instead of everything else or besides it. Picking a picked one besides
    /// lets it go.
    pub fn pick(&mut self, ground: Ground, element: Option<Element>, besides: bool) {
        self.select(ground, |mesh| {
            if !besides {
                mesh.select_all(SelectAction::Deselect);
            }
            let Some(element) = element else {
                return;
            };
            let picks = !(besides && mesh.is_element_selected(element));
            mesh.select_element(element, picks);
            match picks {
                true => mesh.set_active(element),
                false => mesh.history_validate(),
            }
            mesh.select_mode_flush();
        });
    }

    /// Picks the loop an edge lies on, or the ring of edges beside it.
    pub fn pick_loop(&mut self, ground: Ground, element: Element, ring: bool, besides: bool) {
        let Element::Edge(edge) = element else {
            return;
        };
        let action = match besides {
            true => rikka_mesh_edit::PickAction::Toggle,
            false => rikka_mesh_edit::PickAction::Set,
        };
        self.select(ground, |mesh| {
            mesh.pick_loop(edge, ring, action, WalkDelimit::empty())
        });
    }

    /// Takes over the ids the document gave to new points and faces when it took the result in:
    /// `before` is the mesh the result was put into and `after` what came of it. Answers whether
    /// they fit; otherwise [`Session::follow`] is needed.
    pub fn settle(&mut self, before: &Mesh, after: &Mesh) -> bool {
        let given = |on: Domain, name: &str, count: usize, known: &[u32], next: u32| {
            let own = self.state.mesh.attribute::<ElementId>(name, on);
            let mut seen = FxHashSet::default();
            let mut next = next;
            (0..count)
                .map(|at| {
                    let own = own.and_then(|own| own.get(at)).map(|id| id.0);
                    let kept = own.filter(|id| known.binary_search(id).is_ok() && seen.insert(*id));
                    kept.unwrap_or_else(|| {
                        next += 1;
                        next - 1
                    })
                })
                .collect::<Vec<u32>>()
        };
        let (verts, faces) = (self.state.mesh.vert_count(), self.state.mesh.face_count());
        let points = given(
            Domain::Point,
            POINT_ID,
            verts,
            &before.points,
            before.next_point_id,
        );
        let faces = given(
            Domain::Face,
            FACE_ID,
            faces,
            &before.faces,
            before.next_face_id,
        );
        let fits = |ids: &[u32], known: &[u32]| {
            ids.len() == known.len() && ids.iter().all(|id| known.binary_search(id).is_ok())
        };
        if !fits(&points, &after.points) || !fits(&faces, &after.faces) {
            return false;
        }
        for (on, name, ids) in [
            (Domain::Point, POINT_ID, points),
            (Domain::Face, FACE_ID, faces),
        ] {
            if let Some(column) = self.state.mesh.attribute_mut::<ElementId>(name, on) {
                for (own, id) in column.iter_mut().zip(ids) {
                    *own = ElementId(id);
                }
            }
        }
        true
    }

    /// Takes over what someone else changed. What is picked stays picked where it still exists.
    pub fn follow(&mut self, document: &Document) -> Told<()> {
        let mut mesh = mesh_of(document, &self.place)?;
        let mode = self.state.mesh.select_mode();
        let ids = |mesh: &EditMesh, name: &str, on: Domain| -> Vec<ElementId> {
            mesh.attribute::<ElementId>(name, on)
                .map(<[ElementId]>::to_vec)
                .unwrap_or_default()
        };
        let points = ids(&self.state.mesh, POINT_ID, Domain::Point);
        let faces = ids(&self.state.mesh, FACE_ID, Domain::Face);
        let picked_points: FxHashSet<u32> = self
            .state
            .mesh
            .verts()
            .filter(|&vert| self.state.mesh.is_vert_selected(vert))
            .filter_map(|vert| points.get(vert.index()).map(|id| id.0))
            .collect();
        let picked_faces: FxHashSet<u32> = self
            .state
            .mesh
            .faces()
            .filter(|&face| self.state.mesh.is_face_selected(face))
            .filter_map(|face| faces.get(face.index()).map(|id| id.0))
            .collect();
        let points = ids(&mesh, POINT_ID, Domain::Point);
        let faces = ids(&mesh, FACE_ID, Domain::Face);
        mesh.set_select_mode(mode);
        if mode == SelectMode::FACE {
            let held: Vec<_> = mesh
                .faces()
                .filter(|face| picked_faces.contains(&faces[face.index()].0))
                .collect();
            for face in held {
                mesh.select_face(face, true);
            }
        } else {
            let held: Vec<_> = mesh
                .verts()
                .filter(|vert| picked_points.contains(&points[vert.index()].0))
                .collect();
            for vert in held {
                mesh.select_vert(vert, true);
            }
            mesh.select_flush_from_verts(true);
        }
        let layout = self.laid_out(&mesh);
        self.state = State { mesh, layout };
        self.last = None;
        Ok(())
    }
}
