use rikka_compositor_geometry::{Logical, Point, Rect};
use rikka_compositor_seat::{Button, GrabFocus, PointerGrab, PointerHandle, seat};
use rikka_compositor_shell::{PopupEvent, PopupId, PopupParent};
use rikka_compositor_surface::SurfaceId;
use rikka_compositor_types::Press;

use crate::host::Host;

#[derive(Debug)]
struct PopupGrab;

impl PointerGrab<Host> for PopupGrab {
    fn button(&mut self, pointer: &mut PointerHandle<'_, Host>, button: &Button) {
        let at = pointer.location();
        if button.press == Press::Pressed && pointer.state().hit(at).is_none() {
            pointer.end_grab();
            return;
        }
        pointer.button(button);
    }

    fn ended(&mut self, host: &mut Host) {
        for popup in std::mem::take(&mut host.input.grabbing).into_iter().rev() {
            host.shell.dismiss_popup(popup);
        }
        host.refocus();
    }
}

impl Host {
    pub(super) fn popup_event(&mut self, popup: PopupId, event: PopupEvent) {
        match event {
            PopupEvent::Created => {
                self.input.popups.push(popup);
                if let Some(state) = self.shell.popup(popup) {
                    let surface = state.surface();
                    self.surfaces
                        .set_preferred_scale(surface, self.fit.room().scale);
                }
            }
            PopupEvent::InitialCommit | PopupEvent::Reposition { .. } => self.place_popup(popup),
            PopupEvent::Mapped | PopupEvent::Configured { .. } => self.stale = true,
            PopupEvent::Unmapped => self.popup_gone(popup),
            PopupEvent::Destroyed => {
                self.input.popups.retain(|known| *known != popup);
                self.popup_gone(popup);
            }
            PopupEvent::Grab { .. } => self.grab_popup(popup),
        }
    }

    fn place_popup(&mut self, popup: PopupId) {
        let Some(state) = self.shell.popup(popup) else {
            return;
        };
        let Some(parent) = state.parent() else {
            return self.shell.dismiss_popup(popup);
        };
        let room = self.room();
        let around = Rect::new(room.loc - self.content_origin(parent), room.size);
        let geometry = state.positioner().geometry(around);
        self.shell.configure_popup(popup, geometry);
        self.stale = true;
    }

    fn content_origin(&self, parent: PopupParent) -> Point<i32, Logical> {
        match parent {
            PopupParent::Toplevel(toplevel) => self.window_content(toplevel).loc,
            PopupParent::Popup(popup) => {
                let state = self.shell.popup(popup);
                let above = state
                    .and_then(|state| state.parent())
                    .map_or_else(Point::zero, |parent| self.content_origin(parent));
                let within = state
                    .and_then(|state| state.geometry())
                    .map_or_else(Point::zero, |geometry| geometry.loc);
                above + within
            }
            PopupParent::Layer(_) => Point::zero(),
        }
    }

    pub(super) fn popups_of(&self, root: PopupParent) -> Vec<(SurfaceId, Point<i32, Logical>)> {
        self.input
            .popups
            .iter()
            .filter(|popup| self.shell.popup_root(**popup) == Some(root))
            .filter_map(|popup| {
                let state = self.shell.popup(*popup).filter(|state| state.mapped())?;
                let inset = state
                    .window_geometry()
                    .map_or_else(Point::zero, |geometry| geometry.loc);
                let origin = self.content_origin(PopupParent::Popup(*popup));
                Some((state.surface(), origin - inset))
            })
            .collect()
    }

    fn grab_popup(&mut self, popup: PopupId) {
        let first = self.input.grabbing.is_empty();
        self.input.grabbing.push(popup);
        if first {
            let person = self.seat;
            seat(self, person).set_pointer_grab(PopupGrab, GrabFocus::Keep);
        }
        self.refocus();
    }

    fn popup_gone(&mut self, popup: PopupId) {
        let held = self.input.grabbing.len();
        self.input.grabbing.retain(|grabbing| *grabbing != popup);
        self.stale = true;
        if held > 0 && self.input.grabbing.is_empty() {
            let person = self.seat;
            seat(self, person).end_pointer_grab();
        }
        self.refocus();
    }
}
