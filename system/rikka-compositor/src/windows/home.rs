use rikka_compositor_desktop::WindowId;
use rikka_compositor_geometry::{Logical, Rect, Size};
use rikka_compositor_types::OutputId;

use super::Windows;
use crate::context::WindowsCtx;

impl Windows {
    pub(super) fn within(&self, output: OutputId, rect: Rect<i32, Logical>) -> Rect<i32, Logical> {
        let usable = self.usable_area(output);
        let room = Size::new(
            (usable.size.w - rect.size.w).max(0),
            (usable.size.h - rect.size.h).max(0),
        );
        Rect::new(rect.loc.constrain(Rect::new(usable.loc, room)), rect.size)
    }

    pub(super) fn within_reach(
        &self,
        window: WindowId,
        rect: Rect<i32, Logical>,
    ) -> Rect<i32, Logical> {
        let Some(home) = self.output_of(window) else {
            return rect;
        };
        let landing = self.desktop.output_showing_most(rect, Some(home));
        let reached = match self.is_shown(window) {
            true => landing.is_some(),
            false => landing == Some(home),
        };
        match reached {
            true => rect,
            false => self.within(home, rect),
        }
    }
}

impl WindowsCtx<'_> {
    pub(super) fn rehome(&mut self, window: WindowId, area: Rect<i32, Logical>) {
        if self.windows.is_tiled(window) {
            return;
        }
        match self.windows.desktop.rehome(window, area) {
            Ok(true) => {
                self.forget_offered_snap(window);
                self.windows.session_changed();
            }
            Ok(false) => {}
            Err(error) => tracing::debug!("cannot move window to another display: {error}"),
        }
    }

    pub(crate) fn rehome_free(&mut self, window: WindowId, area: Rect<i32, Logical>) {
        if self.windows.mode_of(window).is_free() {
            self.rehome(window, area);
        }
    }
}
