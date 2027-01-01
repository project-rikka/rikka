use rikka_compositor_geometry::{Logical, Point};
use rikka_compositor_protocols::rikka_placement_manager_v1::{
    self as manager, RikkaPlacementManagerV1,
};
use rikka_compositor_protocols::rikka_placement_v1::{self as placement, RikkaPlacementV1};

use super::toplevel_lifecycle::{emit, toplevel_of};
use crate::event::ToplevelEvent;
use crate::host::ShellHost;
use crate::ids::ToplevelId;
use crate::shell::Shell;

#[derive(Debug)]
pub(crate) struct ToplevelPlacement {
    resource: RikkaPlacementV1,
    position: Option<Point<i32, Logical>>,
}

pub(crate) fn manager<S: ShellHost>(
    state: &mut S,
    manager: RikkaPlacementManagerV1,
    request: manager::Request,
) {
    let manager::Request::GetPlacement { id, toplevel } = request else {
        return;
    };
    let Some(toplevel) = toplevel_of(state, &toplevel) else {
        return;
    };
    let Some(record) = state.shell().toplevels.get_mut(toplevel) else {
        return;
    };
    if record.placement.is_some() {
        return manager.post_error(manager::Error::AlreadyUsed);
    }
    id.set_key(toplevel);
    record.placement = Some(ToplevelPlacement {
        resource: id,
        position: None,
    });
}

pub(crate) fn request<S: ShellHost>(
    state: &mut S,
    placement: RikkaPlacementV1,
    request: placement::Request,
) {
    let placement::Request::SetPosition { x, y } = request else {
        return;
    };
    let Some(toplevel) = placement.key::<ToplevelId>() else {
        return;
    };
    let record = state.shell().toplevels.get_mut(toplevel);
    let Some(own) = record.and_then(|record| record.placement.as_mut()) else {
        return;
    };
    own.position = Some(Point::new(x, y));
    emit(state, toplevel, ToplevelEvent::Position);
}

pub(crate) fn destroyed<S: ShellHost>(state: &mut S, placement: RikkaPlacementV1) {
    if let Some(toplevel) = placement.key::<ToplevelId>()
        && let Some(record) = state.shell().toplevels.get_mut(toplevel)
        && let Some(own) = &record.placement
        && own.resource == placement
    {
        record.placement = None;
    }
}

impl ToplevelPlacement {
    pub(crate) fn position(&self) -> Option<Point<i32, Logical>> {
        self.position
    }
}

impl Shell {
    pub fn tell_position(&mut self, toplevel: ToplevelId, position: Point<i32, Logical>) {
        let record = self.toplevels.get_mut(toplevel);
        let Some(placement) = record.and_then(|record| record.placement.as_mut()) else {
            return;
        };
        if placement.position != Some(position) {
            placement.position = Some(position);
            placement.resource.position(position.x, position.y);
        }
    }
}
