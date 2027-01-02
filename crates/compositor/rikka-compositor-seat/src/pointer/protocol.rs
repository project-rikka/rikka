use rikka_compositor_protocols::wl_pointer::{self, Request, WlPointer};

use crate::access::Access;
use crate::host::SeatHost;
use crate::ids::SeatId;
use crate::pointer::cursor::may_set_cursor;
use crate::pointer::cursor::{CursorOwner, in_logical, set_cursor};

pub(crate) fn pointer_request<S: SeatHost>(state: &mut S, pointer: WlPointer, request: Request) {
    let Request::SetCursor {
        serial,
        surface,
        hotspot_x,
        hotspot_y,
    } = request
    else {
        return;
    };
    let Some(seat) = pointer.key::<SeatId>() else {
        return;
    };
    let client = pointer.client();
    if !may_set_cursor(state, seat, CursorOwner::Pointer, client, serial) {
        return;
    }
    let hotspot = in_logical((hotspot_x, hotspot_y), &pointer);
    if let Err(error) = set_cursor(state, seat, CursorOwner::Pointer, surface, hotspot) {
        error.post(&pointer, wl_pointer::Error::Role.code());
    }
}

pub(crate) fn pointer_destroyed<A: Access>(state: &mut A, pointer: WlPointer) {
    let Some(seat) = pointer.key::<SeatId>() else {
        return;
    };
    if let Some(entry) = state.seats().seat_mut(seat) {
        entry.pointer.pointers.remove(&pointer);
    }
}
