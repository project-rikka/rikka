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
    serial: u32,
    asked: Option<Point<i32, Logical>>,
    known: Option<Point<i32, Logical>>,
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
        serial: 0,
        asked: None,
        known: None,
    });
}

pub(crate) fn request<S: ShellHost>(
    state: &mut S,
    placement: RikkaPlacementV1,
    request: placement::Request,
) {
    let placement::Request::SetPosition { serial, x, y } = request else {
        return;
    };
    let Some(toplevel) = placement.key::<ToplevelId>() else {
        return;
    };
    let record = state.shell().toplevels.get_mut(toplevel);
    let Some(own) = record.and_then(|record| record.placement.as_mut()) else {
        return;
    };
    own.serial = serial;
    own.asked = Some(Point::new(x, y));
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
    pub(crate) fn asked(&self) -> Option<Point<i32, Logical>> {
        self.asked
    }

    fn tell(&self, from: Point<i32, Logical>, to: Point<i32, Logical>) {
        if from != to {
            let by = to - from;
            self.resource.moved(self.serial, by.x, by.y);
        }
    }
}

impl Shell {
    fn placement_mut(&mut self, toplevel: ToplevelId) -> Option<&mut ToplevelPlacement> {
        self.toplevels.get_mut(toplevel)?.placement.as_mut()
    }

    /// Tells the client how far its toplevel is from where it asked for.
    pub fn placed_toplevel(
        &mut self,
        toplevel: ToplevelId,
        wanted: Point<i32, Logical>,
        at: Point<i32, Logical>,
    ) {
        if let Some(placement) = self.placement_mut(toplevel) {
            placement.asked = None;
            placement.known = Some(at);
            placement.tell(wanted, at);
        }
    }

    /// Tells the client how far its toplevel is from where the client knew it.
    pub fn moved_toplevel(&mut self, toplevel: ToplevelId, at: Point<i32, Logical>) {
        if let Some(placement) = self.placement_mut(toplevel)
            && let Some(known) = placement.known.replace(at)
        {
            placement.tell(known, at);
        }
    }
}
