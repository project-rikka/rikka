use std::ops::Range;

use crate::access::Access;
use crate::ids::SeatId;
use crate::ime::focus::enter_focus;
use crate::ime::{Composition, InputMethod, composing};

const HIDDEN_CURSOR: i32 = -1;

pub(crate) fn host_input_method<A: Access>(state: &mut A, seat: SeatId) -> bool {
    let Some(entry) = state.seats().seat_mut(seat) else {
        return false;
    };
    match entry.ime.method {
        Some(InputMethod::Host) => return true,
        Some(InputMethod::Client(_)) => return false,
        None => entry.ime.method = Some(InputMethod::Host),
    }
    enter_focus(state, seat);
    true
}

pub(crate) fn preedit<A: Access>(
    state: &mut A,
    seat: SeatId,
    text: &str,
    cursor: Option<Range<usize>>,
) {
    let (begin, end) = cursor.map_or((HIDDEN_CURSOR, HIDDEN_CURSOR), |cursor| {
        (offset(cursor.start), offset(cursor.end))
    });
    deliver(
        state,
        seat,
        &Composition {
            preedit: Some((text.to_owned(), begin, end)),
            ..Composition::default()
        },
    );
}

pub(crate) fn commit_text<A: Access>(state: &mut A, seat: SeatId, text: &str) {
    deliver(
        state,
        seat,
        &Composition {
            commit: Some(text.to_owned()),
            ..Composition::default()
        },
    );
}

fn deliver<A: Access>(state: &mut A, seat: SeatId, composition: &Composition) {
    let hosted = state
        .seats()
        .get(seat)
        .is_some_and(|entry| matches!(entry.ime.method, Some(InputMethod::Host)));
    if hosted {
        composing::deliver(state, seat, composition);
    }
}

fn offset(bytes: usize) -> i32 {
    i32::try_from(bytes).unwrap_or(i32::MAX)
}
