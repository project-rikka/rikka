use rikka_compositor_seat::SeatHost;
use rikka_compositor_shell::ShellHost;
use rikka_compositor_surface::SurfaceId;

use crate::event::{SelectionEvent, SendDrag, SendSelection};
use crate::selections::Selections;

pub trait SelectionHost: SeatHost + ShellHost {
    fn selections(&mut self) -> &mut Selections;

    fn send_selection(&mut self, _request: SendSelection) {}

    fn send_drag(&mut self, _request: SendDrag) {}

    fn foreign_drag_target(&mut self, _surface: SurfaceId) -> bool {
        false
    }

    fn selection_event(&mut self, _event: SelectionEvent) {}
}
