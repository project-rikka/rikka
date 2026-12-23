use rikka_compositor_protocols::zwp_text_input_v3::ZwpTextInputV3;
use rikka_compositor_surface::SurfaceId;

use crate::access::Access;
use crate::event::{Caret, SeatEvent};
use crate::ids::SeatId;
use crate::ime::Composition;
use crate::ime::popup::announce_popups;

#[derive(Debug, Default)]
pub(crate) struct Composing {
    active: Option<(ZwpTextInputV3, SurfaceId)>,
    announced: Option<Caret>,
}

impl Composing {
    pub(crate) fn surface(&self) -> Option<SurfaceId> {
        self.active.as_ref().map(|(_, surface)| *surface)
    }

    pub(crate) fn text_input(&self) -> Option<&ZwpTextInputV3> {
        self.active.as_ref().map(|(text_input, _)| text_input)
    }

    pub(crate) fn is(&self, text_input: &ZwpTextInputV3) -> bool {
        self.text_input() == Some(text_input)
    }
}

pub(crate) fn begin<A: Access>(
    state: &mut A,
    seat: SeatId,
    text_input: ZwpTextInputV3,
    surface: SurfaceId,
) {
    let Some(entry) = state.seats().seat_mut(seat) else {
        return;
    };
    let began = entry
        .ime
        .composing
        .active
        .replace((text_input, surface))
        .is_none();
    if let Some(method) = entry.ime.method_client() {
        method.resource.activate();
    }
    if began {
        state.report(SeatEvent::TextEntry { seat, active: true });
    }
}

pub(crate) fn end<A: Access>(state: &mut A, seat: SeatId) {
    let Some(entry) = state.seats().seat_mut(seat) else {
        return;
    };
    if entry.ime.composing.active.take().is_none() {
        return;
    }
    if let Some(method) = entry.ime.method_client() {
        method.resource.deactivate();
        method.resource.done();
    }
    announce(state, seat);
    state.report(SeatEvent::TextEntry {
        seat,
        active: false,
    });
}

pub(crate) fn deliver<A: Access>(state: &mut A, seat: SeatId, composition: &Composition) {
    let Some(entry) = state.seats().seat_mut(seat) else {
        return;
    };
    let Some(text_input) = entry.ime.composing.text_input() else {
        return;
    };
    let Some(serial) = entry
        .ime
        .text_inputs
        .iter()
        .find(|input| input.resource == *text_input)
        .map(|input| input.commits())
    else {
        return;
    };
    if let Some((text, begin, end)) = &composition.preedit {
        text_input.preedit_string(Some(text.as_str()), *begin, *end);
    }
    if let Some(text) = &composition.commit {
        text_input.commit_string(Some(text.as_str()));
    }
    if let Some((before, after)) = composition.delete {
        text_input.delete_surrounding_text(before, after);
    }
    text_input.done(serial);
}

pub(crate) fn announce<A: Access>(state: &mut A, seat: SeatId) {
    let Some(entry) = state.seats().seat_mut(seat) else {
        return;
    };
    let ime = &mut entry.ime;
    let caret = ime
        .composing
        .active
        .as_ref()
        .and_then(|(text_input, surface)| {
            let rect = ime
                .text_inputs
                .iter()
                .find(|input| input.resource == *text_input)?
                .rect?;
            Some(Caret {
                surface: *surface,
                rect,
            })
        });
    let changed = ime.composing.announced != caret;
    ime.composing.announced = caret;
    announce_popups(state, seat);
    if changed {
        state.report(SeatEvent::Caret { seat, caret });
    }
}
