use rikka_compositor_desktop::Hit;
use rikka_compositor_geometry::{Logical, Point};
use rikka_compositor_input::PointerRestrictions;
use rikka_compositor_seat::{Focus, Motion};

use crate::context::{InputCtx, InputRef, WindowsCtx};
use crate::context::{input_ref, person};
use crate::render::{Scene, monotonic};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PointerRest {
    location: Point<f64, Logical>,
    focus: Option<Focus>,
}

impl WindowsCtx<'_> {
    pub(crate) fn pointer_moved_under(&mut self) {
        let location = self.cursor.position();
        let hit = input_ref!(self).hit_under(location);
        self.follow_pointer(hit);
        self.pointer_follows_surfaces(Scene::Changed);
    }

    pub(crate) fn pointer_follows_surfaces(&mut self, scene: Scene) {
        if scene == Scene::Changed {
            self.input.rest = None;
        }
        let seat = self.input.seat;
        let Some(pointer) = self.seats.get(seat).map(|seat_state| seat_state.pointer()) else {
            return;
        };
        if pointer.grabbed() {
            return;
        }
        let (location, focus) = (pointer.location(), pointer.focus());
        let under = match (focus, pointer.buttons().is_empty()) {
            (_, true) => {
                if self.input.rest == Some(PointerRest { location, focus }) {
                    return;
                }
                input_ref!(self).focus_at(location)
            }
            (Some(held), false) => {
                let Some(origin) = input_ref!(self).surface_origin(held.surface) else {
                    return;
                };
                Some(Focus::new(held.surface, origin.to_f64()))
            }
            (None, false) => return,
        };
        if under == focus {
            self.input.rest = Some(PointerRest { location, focus });
            return;
        }
        self.input.rest = None;
        person!(self).warp(Motion {
            location,
            under,
            time: monotonic(),
        });
    }
}

impl InputRef<'_> {
    pub(crate) fn pointer_rest_after(
        &self,
        hit: Option<Hit>,
        location: Point<f64, Logical>,
    ) -> Option<PointerRest> {
        let pointer = self.seats.get(self.input.seat)?.pointer();
        if pointer.grabbed() || !pointer.buttons().is_empty() || pointer.location() != location {
            return None;
        }
        let focus = pointer.focus();
        (self.focus_in(hit, location) == focus).then_some(PointerRest { location, focus })
    }
}

impl InputCtx<'_> {
    pub(super) fn warp_pointer(&mut self, to: Point<f64, Logical>) {
        let to = self
            .outputs
            .route(false, PointerRestrictions::empty())
            .clamp(to);
        let to = person!(self).constrain(to);
        self.cursor_to(to);
        let under = input_ref!(self).focus_at(to);
        person!(self).warp(Motion {
            location: to,
            under,
            time: monotonic(),
        });
    }
}
