use std::cell::Cell;

use futures_channel::mpsc::{UnboundedReceiver, unbounded};
use rikka_app::WindowShape;
use rikka_app::prelude::*;
use rikka_widgets::column;
use social_workspace::{PaneId, Side};

use crate::social::Social;
use crate::{desk, header};

const WIDTH: f32 = 900.0;
const HEIGHT: f32 = 720.0;
const LEAST_WIDTH: f32 = 420.0;
const LEAST_HEIGHT: f32 = 360.0;

pub(crate) fn pop_out(shared: &mut Shared<Social>, pane: PaneId) {
    let handle = shared.handle();
    let social = shared.get_mut();
    if !social.detach(pane) {
        return;
    }
    let (closer, closing) = unbounded();
    social.satellites.insert(pane, closer);
    open_window(window(handle, pane, closing));
}

fn window(
    shared: Shared<Social>,
    pane: PaneId,
    closing: UnboundedReceiver<()>,
) -> Window<Shared<Social>> {
    let closing = Cell::new(Some(closing));
    Window::new(
        move |_| shared,
        move |shared: &Shared<Social>| view(shared.get(), pane),
    )
    .title_from(move |shared: &Shared<Social>| shared.get().pane_title(pane))
    .size(WIDTH, HEIGHT)
    .min_size(LEAST_WIDTH, LEAST_HEIGHT)
    .on_start(move |_: &mut Social| {
        if let Some(closing) = closing.take() {
            stream(closing, |_: &mut Social, ()| {
                request_window(WindowRequest::Close);
            });
        }
    })
    .on_shape(move |social: &mut Social, shape: WindowShape| {
        social.satellite_shaped(pane, shape.size);
    })
    .on_close_request(move |social: &mut Social| {
        social.satellite_closed(pane);
        request_window(WindowRequest::Close);
    })
    .title_bar(move |shared: &Shared<Social>| shared.get().takes_over_in(pane).is_none())
}

fn view(social: &Social, pane: PaneId) -> Element {
    if !social.is_detached(pane) {
        return Element::empty();
    }
    if let Some(held) = social.takes_over_in(pane) {
        return desk::whole(social, held);
    }
    column! {
        header::view(social, pane, false);
        desk::pane_content(social, pane).grow(1.0).fill_width();
    }
    .fill()
    .background(palette().surface)
    .any()
}

impl Social {
    pub(crate) fn dock(&mut self, pane: PaneId) {
        let focus = self.focus();
        let Some(made) = self.workspace.split(focus, Side::Right) else {
            return;
        };
        self.detached.remove(&pane);
        self.satellite_sizes.remove(&pane);
        if let Some(entry) = self.panes.remove(&pane) {
            self.panes.insert(made, entry);
        }
        if let Some(closer) = self.satellites.remove(&pane)
            && closer.unbounded_send(()).is_err()
        {
            tracing::debug!("a popped-out window closed before it was docked");
        }
        self.focus_on(made);
        self.reshaped();
        self.save_soon();
    }

    pub(crate) fn satellite_closed(&mut self, pane: PaneId) {
        self.satellites.remove(&pane);
        if self.detached.remove(&pane) {
            self.forget_pane(pane);
            self.watch_alerts();
        }
    }

    pub(crate) fn close_satellites(&mut self) {
        for (_, closer) in std::mem::take(&mut self.satellites) {
            if closer.unbounded_send(()).is_err() {
                tracing::debug!("a popped-out window was already gone");
            }
        }
    }
}
