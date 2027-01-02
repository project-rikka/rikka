use rikka_compositor_desktop::{Visibility, WindowId, showing_most};
use rikka_compositor_geometry::{Logical, Point, Rect};
use rikka_compositor_types::{OutputId, OutputLayout};

use super::Windows;
use crate::context::WindowsCtx;

#[derive(Debug)]
pub(super) struct OutputAnchor {
    window: WindowId,
    offset: Point<i32, Logical>,
}

impl Windows {
    pub(super) fn output_anchors(
        &self,
        followed: &[(OutputId, OutputLayout)],
    ) -> Vec<OutputAnchor> {
        self.desktop
            .windows()
            .filter_map(|(window, record)| {
                let free = !matches!(record.visibility(), Visibility::Exiting(_))
                    && !self.is_tiled(window)
                    && self.mode_of(window).is_free();
                let home = record.output().filter(|_| free)?;
                let (_, layout) = followed.iter().find(|(output, _)| *output == home)?;
                Some(OutputAnchor {
                    window,
                    offset: record.geometry().loc - layout.geometry.loc,
                })
            })
            .collect()
    }

    pub(super) fn carry_restores(&mut self, followed: &[(OutputId, OutputLayout)]) {
        let homes: Vec<(WindowId, OutputId)> = self
            .desktop
            .windows()
            .filter_map(|(window, _)| Some((window, self.output_of(window)?)))
            .collect();
        for (window, home) in homes {
            let mut mode = self.mode_of(window);
            for restore in mode.restores_mut() {
                let displays = followed
                    .iter()
                    .map(|(output, layout)| (*output, layout.geometry));
                let Some((output, previous)) = showing_most(*restore, displays) else {
                    continue;
                };
                let now = match self.desktop.output(output) {
                    Some(output) => output.geometry(),
                    None => self.full_area(home),
                };
                restore.loc += now.loc - previous.loc;
            }
            self.set_mode(window, mode);
        }
    }
}

impl WindowsCtx<'_> {
    pub(super) fn restore_anchors(&mut self, anchors: Vec<OutputAnchor>) {
        for OutputAnchor { window, offset } in anchors {
            let Some(geometry) = self
                .windows
                .desktop
                .window(window)
                .map(|record| record.geometry())
            else {
                continue;
            };
            let Some(output) = self.windows.output_of(window) else {
                continue;
            };
            let anchored = Rect::new(self.windows.full_area(output).loc + offset, geometry.size);
            let at = self.windows.within(output, anchored).loc;
            if at != geometry.loc {
                self.move_window(window, at);
            }
        }
    }
}
