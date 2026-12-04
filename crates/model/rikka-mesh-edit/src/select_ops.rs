use crate::ids::{EdgeId, FaceId, VertId};
use crate::mesh::{EditMesh, Flags, SelectMode};
use crate::select::indices_where;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SelectAction {
    Select,
    Deselect,
    Invert,
    #[default]
    Toggle,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Compare {
    #[default]
    Equal,
    NotEqual,
    Greater,
    Less,
}

impl EditMesh {
    fn any_selected(&self) -> bool {
        self.verts().any(|vert| self.is_vert_selected(vert))
            || self.edges().any(|edge| self.is_edge_selected(edge))
            || self.faces().any(|face| self.is_face_selected(face))
    }

    pub fn select_all(&mut self, action: SelectAction) {
        let action = match action {
            SelectAction::Toggle => match self.any_selected() {
                true => SelectAction::Deselect,
                false => SelectAction::Select,
            },
            other => other,
        };
        match action {
            SelectAction::Select => {
                let unselected = |flags: Flags| !flags.intersects(Flags::SELECT | Flags::HIDDEN);
                let verts = indices_where(self.verts.capacity(), |index| {
                    self.verts.is_alive(index as u32) && unselected(self.verts.records[index].flags)
                });
                let edges = indices_where(self.edges.capacity(), |index| {
                    self.edges.is_alive(index as u32) && unselected(self.edges.records[index].flags)
                });
                let faces = indices_where(self.faces.capacity(), |index| {
                    self.faces.is_alive(index as u32) && unselected(self.faces.records[index].flags)
                });
                for index in verts {
                    self.mark_vert(VertId(index), Flags::SELECT, true);
                }
                for index in edges {
                    self.mark_edge(EdgeId(index), Flags::SELECT, true);
                }
                for index in faces {
                    self.mark_face(FaceId(index), Flags::SELECT, true);
                }
            }
            SelectAction::Deselect | SelectAction::Toggle => self.deselect_all(),
            SelectAction::Invert => {
                if self.select_mode.contains(SelectMode::VERT) {
                    for vert in self.verts().collect::<Vec<_>>() {
                        if !self.is_vert_hidden(vert) {
                            self.select_vert(vert, !self.is_vert_selected(vert));
                        }
                    }
                } else if self.select_mode.contains(SelectMode::EDGE) {
                    for edge in self.edges().collect::<Vec<_>>() {
                        if !self.is_edge_hidden(edge) {
                            self.select_edge(edge, !self.is_edge_selected(edge));
                        }
                    }
                } else {
                    for face in self.faces().collect::<Vec<_>>() {
                        if !self.is_face_hidden(face) {
                            self.select_face(face, !self.is_face_selected(face));
                        }
                    }
                }
                self.select_mode_flush();
            }
        }
        self.touch_selection();
    }

    pub fn deselect_all(&mut self) {
        let selected = |flags: Flags| flags.contains(Flags::SELECT);
        let verts = indices_where(self.verts.capacity(), |index| {
            selected(self.verts.records[index].flags)
        });
        let edges = indices_where(self.edges.capacity(), |index| {
            selected(self.edges.records[index].flags)
        });
        let faces = indices_where(self.faces.capacity(), |index| {
            selected(self.faces.records[index].flags)
        });
        for index in verts {
            self.mark_vert(VertId(index), Flags::SELECT, false);
        }
        for index in edges {
            self.mark_edge(EdgeId(index), Flags::SELECT, false);
        }
        for index in faces {
            self.mark_face(FaceId(index), Flags::SELECT, false);
        }
        self.history.clear();
        self.touch_selection();
    }
}
