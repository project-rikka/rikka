use rikka_compositor_types::{OutputId, OutputLayout};

use super::tiling::Landing;
use crate::context::WindowsCtx;

impl WindowsCtx<'_> {
    fn display_changed(&mut self, output: OutputId, previous: OutputLayout, layout: OutputLayout) {
        self.arrange_layers(output);
        self.work_area_changed(output);
        if previous.geometry.size != layout.geometry.size
            && let Some((lock, _)) = self.windows.desktop.lock_surface_on(output)
        {
            self.shell
                .configure_lock_surface(lock, layout.geometry.size);
        }
    }

    pub(crate) fn windows_follow_displays(
        &mut self,
        followed: &[(OutputId, OutputLayout)],
        shown: &[OutputId],
    ) {
        let layouts = self.outputs.wayland().layouts();
        let previous = |output: OutputId| {
            followed
                .iter()
                .find(|(followed, _)| *followed == output)
                .map(|(_, layout)| *layout)
        };
        let gone: Vec<OutputId> = followed
            .iter()
            .map(|(id, _)| *id)
            .filter(|id| !shown.contains(id))
            .collect();
        let moved = !gone.is_empty()
            || shown
                .iter()
                .any(|output| previous(*output) != layouts.get(*output));
        if !moved {
            return;
        }
        let anchors = self.windows.output_anchors(followed);
        for output in gone {
            self.display_gone(output);
        }
        for output in shown {
            match (previous(*output), layouts.get(*output)) {
                (Some(before), Some(now)) if before == now => {}
                (Some(before), Some(now)) => {
                    self.display_changed(*output, before, now);
                }
                (None, Some(_)) => self.display_arrived(*output),
                (_, None) => {}
            }
        }
        self.windows.carry_restores(followed);
        self.restore_anchors(anchors);
    }

    fn display_arrived(&mut self, output: OutputId) {
        match self.windows.desktop.add_output(output) {
            Ok(strays) if !strays.is_empty() => {
                tracing::debug!("{} window(s) moved back to an output", strays.len());
                for window in strays {
                    self.tile_window(window);
                }
            }
            Ok(_) => {}
            Err(error) => return tracing::warn!("cannot add output to desktop: {error}"),
        }
        self.arrange_layers(output);
        self.work_area_changed(output);
        self.refocus(None);
    }

    fn display_gone(&mut self, output: OutputId) {
        let orphans = self.windows.tiling.forget(output);
        let removed = match self.windows.desktop.remove_output(output) {
            Ok(removed) => removed,
            Err(error) => return tracing::warn!("cannot remove output: {error}"),
        };
        for layer in removed.layers {
            self.shell.close_layer(layer);
            self.windows.forget_layer(layer);
        }
        for (number, window) in orphans {
            let Some(workspace) = self
                .windows
                .desktop
                .window(window)
                .and_then(|record| record.workspace())
            else {
                continue;
            };
            let onto = rikka_compositor_desktop::Workspace::new(workspace.output(), number);
            self.windows.place_tile(onto, window, Landing::Beside(None));
        }
        let refuge = self.windows.desktop.outputs().next().map(|(id, _)| id);
        if let Some(refuge) = refuge {
            self.arrange_layers(refuge);
            self.work_area_changed(refuge);
        }
        self.refocus(None);
    }
}
