use rikka_compositor_output::{OutputHost, Outputs};
use rikka_compositor_protocols::wl_output::WlOutput;
use rikka_compositor_seat::{ConstraintState, SeatEvent, SeatHost, Seats};
use rikka_compositor_server::DisplayHandle;
use rikka_compositor_shell::{Shell, ShellEvent, ShellHost, TokenRequest};
use rikka_compositor_surface::{
    BufferChange, Changes, Committed, SurfaceHost, SurfaceId, Surfaces,
};
use rikka_compositor_types::OutputId;

use crate::host::Host;

impl SurfaceHost for Host {
    fn surfaces(&mut self) -> &mut Surfaces {
        &mut self.surfaces
    }

    fn committed(&mut self, commit: &Committed) {
        rikka_compositor_seat::surface_committed(self, commit);
        if commit.buffer != BufferChange::Unchanged || commit.changes.contains(Changes::DAMAGE) {
            self.pictures.update(&mut self.surfaces, commit.surface);
        }
        self.stale = true;
        if commit
            .changes
            .intersects(Changes::FRAME_CALLBACKS | Changes::FEEDBACK)
        {
            self.request_frame();
        }
    }

    fn destroyed(&mut self, surface: SurfaceId) {
        rikka_compositor_seat::surface_destroyed(self, surface);
        self.pictures.forget(surface);
        self.stale = true;
    }

    fn wants_refresh(&mut self, _output: OutputId) {
        self.request_frame();
    }

    fn output_of(&mut self, output: &WlOutput) -> Option<OutputId> {
        self.outputs.output_of(output)
    }
}

impl ShellHost for Host {
    fn shell(&mut self) -> &mut Shell {
        &mut self.shell
    }

    fn shell_event(&mut self, event: ShellEvent) {
        match event {
            ShellEvent::Toplevel { toplevel, event } => self.toplevel_event(toplevel, event),
            ShellEvent::Popup { popup, event } => self.popup_event(popup, event),
            ShellEvent::Activate { surface, .. } => self.raise_surface(surface),
            ShellEvent::Pong { .. }
            | ShellEvent::Unresponsive { .. }
            | ShellEvent::Bell { .. }
            | ShellEvent::Layer { .. }
            | ShellEvent::Lock(_)
            | ShellEvent::XwaylandAssociated { .. } => {}
        }
    }

    fn admit_activation(&mut self, _request: &TokenRequest) -> bool {
        true
    }
}

impl SeatHost for Host {
    fn seats(&mut self) -> &mut Seats {
        &mut self.seats
    }

    fn display(&self) -> &DisplayHandle<Host> {
        &self.display
    }

    fn seat_event(&mut self, event: SeatEvent) {
        rikka_compositor_selection::seat_event(self, &event);
        match event {
            SeatEvent::Cursor { image, .. } => {
                self.input.cursor = image;
                self.stale = true;
            }
            SeatEvent::Constraint { state, .. } => {
                self.input.locked = state == ConstraintState::Locked;
                self.stale = true;
            }
            SeatEvent::Caret { caret, .. } => {
                self.text.caret = caret;
                self.stale = true;
            }
            SeatEvent::TextEntry { active, .. } => self.text_entered(active),
            SeatEvent::TextContent { hint, purpose, .. } => self.text_described(hint, purpose),
            _ => {}
        }
    }
}

impl OutputHost for Host {
    fn outputs(&mut self) -> &mut Outputs {
        &mut self.outputs
    }

    fn output_bound(&mut self, _output: OutputId, resource: &WlOutput) {
        let client = resource.client();
        for placed in &self.placed {
            let ours = self
                .surfaces
                .get(placed.surface)
                .is_some_and(|state| state.client() == client);
            if ours {
                self.surfaces.enter(placed.surface, resource);
            }
        }
    }
}
