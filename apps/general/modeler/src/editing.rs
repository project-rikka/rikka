use std::sync::Arc;

use glam::{Quat, Vec2, Vec3};
use modeler_session::{
    Area, Falloff, Ground, Hold, Kind, Lay, Layout, Manner, Mark, Modal, Operation, Reach, Session,
    Sight, Transform,
};
use modeler_view::Workpiece;
use modeler_workshop::{Line, Made, Standing, Ticket, VersionId};
use rikka_app::prelude::*;
use rikka_mesh_edit::{EditMesh, Element as Piece, SelectAction, SelectMode};
use rikka_model::Bounds;
use rikka_rk3d::{Part, PartRef};

use crate::easel::{Pointing, Seen};
use crate::gizmo::{Gizmo, Handle};
use crate::modeler::{Editing, Modeler, Moving, Running};
use crate::tool::Tool;
use crate::uv::pick_island;
use crate::workspace::Workspace;

const USUAL_REACH: f32 = 0.05;
const DRAGGED: f32 = 4.0;

fn transform_name(transform: &Transform) -> Label {
    if transform.scale != Vec3::ONE {
        tr!("modeler.operation.scale")
    } else if transform.turn != Quat::IDENTITY {
        tr!("modeler.operation.turn")
    } else {
        tr!("modeler.operation.move")
    }
}

fn lay_name(lay: &Lay) -> Label {
    match lay {
        Lay::Transform(transform) => {
            let name = transform_name(transform);
            tr!("modeler.uv.of", name = name.as_str())
        }
        Lay::Unwrap { .. } => tr!("modeler.uv.unwrap"),
        Lay::Relax { .. } => tr!("modeler.uv.relax"),
        Lay::Pack { .. } => tr!("modeler.uv.pack"),
        Lay::EvenOut => tr!("modeler.uv.even_out"),
        Lay::Straighten => tr!("modeler.uv.straighten"),
        Lay::Align(_) => tr!("modeler.uv.align"),
        Lay::Stitch => tr!("modeler.uv.stitch"),
        Lay::TearOff => tr!("modeler.uv.tear_off"),
        Lay::Pin(true) => tr!("modeler.uv.pin"),
        Lay::Pin(false) => tr!("modeler.uv.unpin"),
    }
}

pub(crate) fn operation_name(operation: &Operation) -> Label {
    match operation {
        Operation::Transform(transform) => transform_name(transform),
        Operation::Lay(lay) => lay_name(lay),
        Operation::Extrude { .. } => tr!("modeler.operation.extrude"),
        Operation::Inset { .. } => tr!("modeler.operation.inset"),
        Operation::Bevel { .. } => tr!("modeler.operation.bevel"),
        Operation::LoopCut { .. } => tr!("modeler.operation.loop_cut"),
        Operation::Subdivide => tr!("modeler.operation.subdivide"),
        Operation::Smooth { .. } => tr!("modeler.operation.smooth"),
        Operation::Delete(modeler_session::Delete::Dissolve) => {
            tr!("modeler.operation.dissolve")
        }
        Operation::Delete(_) => tr!("modeler.operation.delete"),
        Operation::Merge(_) => tr!("modeler.operation.merge"),
        Operation::Fill(_) => tr!("modeler.operation.fill"),
        Operation::Bridge { .. } => tr!("modeler.operation.bridge"),
        Operation::Duplicate => tr!("modeler.operation.duplicate"),
        Operation::Flip => tr!("modeler.operation.flip"),
        Operation::FaceOutwards => tr!("modeler.operation.face_outwards"),
        Operation::Mark {
            mark: Mark::Seam, ..
        } => tr!("modeler.operation.seam"),
        Operation::Mark {
            mark: Mark::Sharp, ..
        } => tr!("modeler.operation.sharp"),
        Operation::Mark {
            mark: Mark::Smooth, ..
        } => tr!("modeler.operation.shade"),
        Operation::Material(_) => tr!("modeler.operation.material"),
    }
}

impl Editing {
    /// The values of the last operation can no longer be changed.
    fn let_go(&mut self) {
        (self.last, self.wanted) = (None, None);
    }

    /// Something works on the mesh that would lose its ground if the mesh changed.
    fn is_busy(&self) -> bool {
        self.moving.is_some() || self.running.is_some()
    }
}

impl Modeler {
    pub(crate) fn mesh(&self) -> Option<&EditMesh> {
        Some(self.editing.as_ref()?.session.mesh())
    }

    pub(crate) fn has_picked(&self) -> bool {
        self.mesh()
            .is_some_and(|mesh| mesh.verts().any(|vert| mesh.is_vert_selected(vert)))
    }

    pub(crate) fn is_moving(&self) -> bool {
        let editing = self.editing.as_ref();
        editing.is_some_and(|editing| editing.moving.is_some())
    }

    /// An operation runs beside the window, so the mesh stays as it is.
    pub(crate) fn is_running(&self) -> bool {
        let editing = self.editing.as_ref();
        editing.is_some_and(|editing| editing.running.is_some())
    }

    pub(crate) fn gizmo(&self, ground: Ground) -> Option<Gizmo> {
        let is_wanted = self.tool.has_gizmo()
            && (ground == Ground::Layout) == (self.workspace == Workspace::Uv);
        let editing = self.editing.as_ref().filter(|_| is_wanted)?;
        let (pivot, _) = editing.session.middle(ground)?;
        Some(Gizmo {
            tool: self.tool,
            pivot,
            is_flat: ground == Ground::Layout,
        })
    }

    /// Where the pointer is or was last.
    pub(crate) fn ground(&self) -> Ground {
        let editing = self.editing.as_ref();
        editing.map_or(Ground::Model, |editing| editing.ground)
    }

    pub(crate) fn view(&self, ground: Ground, size: Vec2) -> Option<rikka_spatial::View> {
        match ground {
            Ground::Model => self.scene.lock().sight(size),
            Ground::Layout => self.uv.sheet.lock().sight(size),
        }
    }

    pub(crate) fn choose(&mut self, place: PartRef) {
        if self.paints() {
            return self.choose_painted(place);
        }
        self.chosen = Some(place);
        if self.editing.is_some() {
            self.drop_moving();
            self.editing = None;
            self.start_editing();
            if self.editing.is_none() {
                self.stop_editing();
            }
        }
    }

    pub(crate) fn toggle_editing(&mut self) {
        match self.editing.is_some() {
            true => self.stop_editing(),
            false => self.start_editing(),
        }
    }

    pub(crate) fn start_editing(&mut self) {
        let Some(base) = self.document().cloned() else {
            self.workspace = Workspace::Modelling;
            return;
        };
        let first = || base.parts().next().map(|(place, _)| place);
        let Some(place) = self.chosen.clone().or_else(first) else {
            self.workspace = Workspace::Modelling;
            return;
        };
        match Session::new(&base, &place, SelectMode::VERT) {
            Ok(session) => {
                self.chosen = Some(place);
                self.editing = Some(Editing {
                    session,
                    line: Line::new(base),
                    last: None,
                    moving: None,
                    marquee: None,
                    ground: Ground::Model,
                    pointer: Vec2::ZERO,
                    size: Vec2::ONE,
                    wanted: None,
                    running: None,
                });
                self.lay_out(None);
                self.stage();
            }
            Err(reason) => {
                self.workspace = Workspace::Modelling;
                self.tell(tr!("modeler.refused", reason = reason.as_str()));
            }
        }
    }

    fn stop_editing(&mut self) {
        self.drop_moving();
        self.editing = None;
        self.workspace = Workspace::Modelling;
        self.redraw();
        self.stage();
    }

    /// Shows the edited mesh as it is now.
    pub(crate) fn redraw(&mut self) {
        let uv = self.layout().map(Layout::uv);
        let piece = self
            .mesh()
            .map(|mesh| Workpiece::new(mesh, self.habits.is_through, uv));
        self.scene.lock().edit(piece);
        self.redraw_layout();
    }

    /// Brings the edited mesh up to a document someone else changed.
    pub(crate) fn follow_document(&mut self) {
        let Some(document) = self.document().cloned() else {
            return;
        };
        let Some(editing) = &mut self.editing else {
            return;
        };
        if editing.line.is_waiting() || editing.is_busy() || editing.line.is_at(&document) {
            return;
        }
        let is_other = document.info.id != editing.line.base().info.id;
        if is_other || editing.session.follow(&document).is_err() {
            self.stop_editing();
            return;
        }
        editing.line.follow(document);
        editing.let_go();
        self.redraw();
    }

    /// Runs an operation and keeps what it made.
    pub(crate) fn perform(&mut self, operation: Operation) {
        if operation.takes_long() {
            return self.run_beside(operation, None);
        }
        let Some(editing) = &mut self.editing else {
            return;
        };
        match editing.session.run(operation) {
            Ok(()) => self.keep(None),
            Err(reason) => self.tell(tr!("modeler.refused", reason = reason.as_str())),
        }
    }

    /// Changes the values of the last operation.
    pub(crate) fn adjust(&mut self, operation: Operation) {
        let Some(editing) = &mut self.editing else {
            return;
        };
        if editing.line.is_waiting() {
            editing.wanted = Some(operation);
            return;
        }
        let Some((before, made)) = editing.last.clone() else {
            return;
        };
        if operation.takes_long() {
            return self.run_beside(operation, Some((before, made)));
        }
        match editing.session.adjust(operation) {
            Ok(()) => {
                editing.line.follow(before);
                self.keep(made);
            }
            Err(reason) => self.tell(tr!("modeler.refused", reason = reason.as_str())),
        }
    }

    /// Runs an operation without holding the window up, or the last one again with other values.
    fn run_beside(
        &mut self,
        operation: Operation,
        again: Option<(Arc<rikka_rk3d::Document>, Option<VersionId>)>,
    ) {
        let Some(editing) = &mut self.editing else {
            return;
        };
        let mark = Arc::new(());
        editing.running = Some(Running {
            name: operation_name(&operation),
            mark: Arc::clone(&mark),
        });
        let mut session = editing.session.clone();
        let is_again = again.is_some();
        spawn_blocking(
            move || {
                let ran = match is_again {
                    true => session.adjust(operation),
                    false => session.run(operation),
                };
                ran.map(|()| session)
            },
            move |modeler: &mut Modeler, ran: Result<Session, String>| {
                let editing = modeler.editing.as_mut().filter(|editing| {
                    let running = editing.running.as_ref();
                    running.is_some_and(|running| Arc::ptr_eq(&running.mark, &mark))
                });
                let Some(editing) = editing else {
                    return skip_view();
                };
                editing.running = None;
                match ran {
                    Ok(session) => {
                        editing.session = session;
                        let amends = again.clone().and_then(|(before, made)| {
                            editing.line.follow(before);
                            made
                        });
                        modeler.keep(amends);
                    }
                    Err(reason) => {
                        modeler.tell(tr!("modeler.refused", reason = reason.as_str()));
                        modeler.follow_document();
                    }
                }
            },
        );
    }

    /// Hands the mesh in as it is after the last operation, in the place of a version or after
    /// the current one.
    fn keep(&mut self, amends: Option<VersionId>) {
        self.redraw();
        let Some(editing) = &mut self.editing else {
            return;
        };
        let Some(name) = editing.session.last().map(operation_name) else {
            return;
        };
        let place = editing.session.place().clone();
        let mesh = editing.session.result();
        let (base, ticket) = editing.line.hand_in();
        editing.let_go();
        editing.last = ticket.before.clone().map(|before| (before, None));
        self.change(
            &name,
            base,
            amends,
            move |document| modeler_edit::with_mesh(document, &place, mesh),
            move |modeler, made| modeler.kept(&ticket, &made),
        );
    }

    /// Goes on from the version a change made, or from what was handed in while something works on
    /// the mesh.
    fn kept(&mut self, ticket: &Ticket, made: &Result<Made, String>) {
        if let Err(reason) = made {
            self.tell(tr!("modeler.refused", reason = reason.as_str()));
        }
        let (Some(document), Some(editing)) = (self.document().cloned(), &mut self.editing) else {
            return;
        };
        match (editing.line.settle(ticket, made), made) {
            (Standing::Waiting, _) => {}
            (_, Err(_)) => {
                (editing.moving, editing.running) = (None, None);
                self.follow_document();
            }
            _ if editing.is_busy() => {}
            (Standing::Apart, Ok(_)) => self.follow_document(),
            (Standing::Level, Ok(made)) => {
                let place = editing.session.place().clone();
                let before = ticket.before.as_ref().filter(|before| {
                    let old = before.part(&place).map(Part::edited_mesh);
                    let new = document.part(&place).map(Part::edited_mesh);
                    old.zip(new)
                        .is_some_and(|(old, new)| editing.session.settle(old, new))
                });
                match before {
                    Some(before) => {
                        editing.line.follow(document);
                        editing.last = Some((Arc::clone(before), Some(made.version)));
                        if let Some(operation) = editing.wanted.take() {
                            self.adjust(operation);
                        }
                    }
                    None => self.follow_document(),
                }
            }
        }
    }

    /// Changes what is picked where the pointer is.
    pub(crate) fn select(&mut self, change: impl FnOnce(&mut EditMesh)) {
        self.select_in(self.ground(), change);
    }

    pub(crate) fn select_in(&mut self, ground: Ground, change: impl FnOnce(&mut EditMesh)) {
        if let Some(editing) = &mut self.editing {
            editing.session.select(ground, change);
            editing.let_go();
            self.redraw();
        }
    }

    pub(crate) fn pick_kind(&mut self, mode: SelectMode) {
        self.habits.takes_islands = false;
        self.select(|mesh| mesh.change_select_mode(mode, false));
    }

    pub(crate) fn toggle_through(&mut self) {
        self.habits.is_through = !self.habits.is_through;
        self.redraw();
    }

    pub(crate) fn toggle_reach(&mut self) {
        self.habits.reach = match self.habits.reach {
            Some(_) => None,
            None => Some(Reach {
                radius: USUAL_REACH,
                falloff: Falloff::Smooth,
                connected: true,
            }),
        };
    }

    pub(crate) fn frame_picked(&mut self) {
        let ground = self.ground();
        let editing = self.editing.as_ref();
        let Some(mesh) = editing.and_then(|editing| editing.session.seen(ground)) else {
            return self.recenter();
        };
        let picked = mesh.verts().filter(|&vert| mesh.is_vert_selected(vert));
        let bounds = Bounds::from_points(picked.map(|vert| mesh.position(vert)));
        if bounds.is_empty() {
            return self.recenter();
        }
        match ground {
            Ground::Model => self.scene.lock().frame(bounds),
            Ground::Layout => self.uv.sheet.lock().frame(bounds),
        }
        request_frame();
    }

    /// Picks everything connected to what is under the pointer.
    pub(crate) fn pick_linked_here(&mut self) {
        let Some(element) = self.element_here() else {
            return;
        };
        self.select(|mesh| mesh.select_linked_pick(element, true, Default::default()));
    }

    fn element_here(&self) -> Option<Piece> {
        let editing = self.editing.as_ref()?;
        let ground = editing.ground;
        let mesh = editing.session.seen(ground)?;
        let view = self.view(ground, editing.size)?;
        let is_through = self.habits.is_through || ground == Ground::Layout;
        Sight::new(mesh, view, is_through).element(editing.pointer, mesh.select_mode())
    }

    /// Starts a movement at the pointer.
    pub(crate) fn begin(&mut self, kind: Kind) {
        let Some(editing) = &self.editing else {
            return;
        };
        let at = editing.pointer;
        self.begin_at(kind, at, None, false);
    }

    fn begin_at(&mut self, kind: Kind, at: Vec2, hold: Handle, is_held: bool) {
        let habits = self.habits;
        let ground = self.ground();
        let size = self.editing.as_ref().map(|editing| editing.size);
        let Some(view) = size.and_then(|size| self.view(ground, size)) else {
            return;
        };
        let Some(editing) = &mut self.editing else {
            return;
        };
        let mesh = editing.session.mesh();
        let ends = match kind {
            Kind::LoopCut(edge) => Some(mesh.edge_verts(edge).map(|vert| mesh.position(vert))),
            _ => None,
        };
        let middle = match ends {
            Some([a, b]) => Some(((a + b) * 0.5, Vec3::Y)),
            None => editing.session.middle(ground),
        };
        let Some(middle) = middle else {
            return self.tell(tr!("modeler.nothing_picked"));
        };
        let mut modal = Modal::new(kind, view, middle, at)
            .on(ground)
            .with_reach(habits.reach)
            .with_mirror(habits.is_mirrored);
        if let Some(hold) = hold {
            modal = modal.with_hold(hold);
        }
        if let Some(ends) = ends {
            modal = modal.with_edge(ends);
        }
        editing.let_go();
        editing.moving = Some(Moving {
            modal,
            is_held,
            has_run: false,
            is_due: false,
        });
        self.run_moving();
    }

    /// Runs the movement as the pointer has it now.
    fn run_moving(&mut self) {
        let Some(editing) = &mut self.editing else {
            return;
        };
        let Some(moving) = &mut editing.moving else {
            return;
        };
        moving.is_due = false;
        let operation = moving.modal.operation();
        let ran = match moving.has_run {
            true => editing.session.adjust(operation),
            false => editing.session.run(operation),
        };
        moving.has_run |= ran.is_ok();
        self.redraw();
    }

    /// Brings the movement up to the pointer, however often that moved since the last time.
    fn catch_up(&mut self) {
        match self.moving_mut().is_some_and(|moving| moving.is_due) {
            true => self.run_moving(),
            false => skip_view(),
        }
    }

    fn take_moving(&mut self) {
        if self.moving_mut().is_some_and(|moving| moving.is_due) {
            self.run_moving();
        }
        let moving = self.editing.as_mut().and_then(|one| one.moving.take());
        match moving.map(|moving| moving.has_run) {
            Some(true) => self.keep(None),
            Some(false) => {
                self.redraw();
                self.follow_document();
            }
            None => {}
        }
    }

    pub(crate) fn drop_moving(&mut self) {
        if let Some(editing) = &mut self.editing
            && let Some(moving) = editing.moving.take()
        {
            if moving.has_run {
                editing.session.cancel();
            }
            self.redraw();
            self.follow_document();
        }
    }

    pub(crate) fn duplicate(&mut self) {
        self.perform(Operation::Duplicate);
        self.begin(Kind::Move);
    }

    pub(crate) fn point(&mut self, ground: Ground, pointing: Pointing) {
        if self.paints() {
            return self.point_brush(ground, pointing);
        }
        if self.is_running() && !matches!(pointing, Pointing::Cancel) {
            return skip_view();
        }
        let is_elsewhere = self
            .moving_mut()
            .is_some_and(|moving| moving.modal.ground() != ground);
        if is_elsewhere && matches!(pointing, Pointing::Move { .. }) {
            return skip_view();
        }
        let is_new = self.ground() != ground;
        if let Some(editing) = &mut self.editing
            && !is_elsewhere
        {
            editing.ground = ground;
        }
        match pointing {
            Pointing::Move {
                at, size, manner, ..
            } => self.point_to(at, size, manner, is_new),
            Pointing::Press {
                at,
                size,
                modifiers,
                handle,
                ..
            } => {
                if let Some(editing) = &mut self.editing {
                    (editing.pointer, editing.size) = (at, size);
                    self.press(at, modifiers, handle);
                }
            }
            Pointing::Release { at, modifiers } => self.release(at, modifiers),
            Pointing::Cancel => {
                self.drop_moving();
                if let Some(editing) = &mut self.editing {
                    editing.marquee = None;
                }
            }
            Pointing::Key(key, modifiers) => self.steer(key, modifiers),
            Pointing::Step(more) => {
                if let Some(moving) = self.moving_mut() {
                    moving.modal.step(more);
                    self.run_moving();
                }
            }
        }
    }

    fn moving_mut(&mut self) -> Option<&mut Moving> {
        self.editing.as_mut()?.moving.as_mut()
    }

    fn point_to(&mut self, at: Vec2, size: Vec2, manner: Manner, is_new: bool) {
        let Some(editing) = &mut self.editing else {
            return skip_view();
        };
        (editing.pointer, editing.size) = (at, size);
        if let Some(moving) = &mut editing.moving {
            moving.modal.move_to(at, manner);
            if !std::mem::replace(&mut moving.is_due, true) {
                let _ = self.sender.send(Modeler::catch_up);
            }
            return skip_view();
        }
        match &mut editing.marquee {
            Some((_, to)) => *to = at,
            None if is_new => {}
            None => skip_view(),
        }
    }

    fn press(&mut self, at: Vec2, modifiers: Modifiers, handle: Option<Handle>) {
        if let Some(moving) = self.moving_mut() {
            if moving.modal.let_slide() {
                moving.is_held = true;
                return;
            }
            return self.take_moving();
        }
        if let (Some(handle), Some(kind)) = (handle, self.tool.kind()) {
            return self.begin_at(kind, at, handle, true);
        }
        match self.tool {
            Tool::LoopCut if self.ground() == Ground::Model => {
                self.cut_loop();
                if let Some(moving) = self.moving_mut() {
                    moving.is_held = moving.modal.let_slide();
                }
            }
            Tool::Extrude | Tool::Inset | Tool::Bevel if self.has_picked() => {
                if let Some(kind) = self.tool.kind() {
                    self.begin_at(kind, at, None, true);
                }
            }
            _ if modifiers.alt => self.pick_loop(at, modifiers),
            _ => {
                if let Some(editing) = &mut self.editing {
                    editing.marquee = Some((at, at));
                }
            }
        }
    }

    fn release(&mut self, at: Vec2, modifiers: Modifiers) {
        if let Some(moving) = self.moving_mut() {
            if moving.is_held {
                self.take_moving();
            }
            return;
        }
        let ground = self.ground();
        let is_through = self.habits.is_through || ground == Ground::Layout;
        let takes_islands = self.habits.takes_islands && ground == Ground::Layout;
        let Some(editing) = &mut self.editing else {
            return;
        };
        let Some((from, _)) = editing.marquee.take() else {
            return;
        };
        let size = editing.size;
        let Some(view) = self.view(ground, size) else {
            return;
        };
        let Some(editing) = &mut self.editing else {
            return;
        };
        let Some(mesh) = editing.session.seen(ground) else {
            return;
        };
        let mode = mesh.select_mode();
        let sight = Sight::new(mesh, view, is_through);
        if from.distance(at) < DRAGGED {
            let element = sight.element(at, mode);
            match takes_islands {
                true => editing
                    .session
                    .select(ground, |mesh| pick_island(mesh, element, modifiers.shift)),
                false => editing.session.pick(ground, element, modifiers.shift),
            }
        } else {
            let held = sight.within(&Area::Box(from, at), mode);
            editing.session.select(ground, |mesh| {
                if !modifiers.shift && !modifiers.control {
                    mesh.select_all(SelectAction::Deselect);
                }
                for element in held {
                    match takes_islands {
                        true => {
                            mesh.select_linked_pick(element, !modifiers.control, Default::default())
                        }
                        false => mesh.select_element(element, !modifiers.control),
                    }
                }
                mesh.select_mode_flush();
            });
        }
        editing.let_go();
        self.redraw();
    }

    fn edge_at(&self, at: Vec2) -> Option<rikka_mesh_edit::EdgeId> {
        let editing = self.editing.as_ref()?;
        let view = self.view(editing.ground, editing.size)?;
        let is_through = self.habits.is_through || editing.ground == Ground::Layout;
        let sight = Sight::new(editing.session.seen(editing.ground)?, view, is_through);
        sight.edge(at).map(|(edge, _)| edge)
    }

    fn pick_loop(&mut self, at: Vec2, modifiers: Modifiers) {
        let Some(edge) = self.edge_at(at) else {
            return;
        };
        if let Some(editing) = &mut self.editing {
            let element = Piece::Edge(edge);
            let (ring, besides) = (modifiers.control, modifiers.shift);
            let ground = editing.ground;
            editing.session.pick_loop(ground, element, ring, besides);
            editing.let_go();
            self.redraw();
        }
    }

    /// Cuts the ring under the pointer. The cut slides once it is pressed.
    pub(crate) fn cut_loop(&mut self) {
        let Some(editing) = &self.editing else {
            return;
        };
        let at = editing.pointer;
        match self.edge_at(at) {
            Some(edge) => self.begin_at(Kind::LoopCut(edge), at, None, false),
            None => self.tell(tr!("modeler.no_edge")),
        }
    }

    /// A key while a movement is under way.
    fn steer(&mut self, key: Key, modifiers: Modifiers) {
        match key {
            Key::Escape => return self.drop_moving(),
            Key::Enter | Key::Space => return self.take_moving(),
            _ => {}
        }
        let Some(moving) = self.moving_mut() else {
            return;
        };
        let modal = &mut moving.modal;
        match key {
            Key::Char(name @ 'x'..='z') => {
                let axis = name as usize - 'x' as usize;
                modal.keep_to(match modifiers.shift {
                    true => Hold::Plane(axis),
                    false => Hold::Axis(axis),
                });
            }
            Key::Char(character) => {
                modal.type_in(character);
            }
            Key::Backspace => {
                modal.erase();
            }
            _ => return,
        }
        self.run_moving();
    }
}
