use rikka_compositor_desktop::{Placement, WindowId, WindowKind};
use rikka_compositor_geometry::{Logical, Point, Rect, Size};
use rikka_compositor_shell::ToplevelId;

use crate::context::{WindowsCtx, WindowsRef, windows_ref};

#[derive(Debug, Clone, Copy)]
pub(crate) struct Spot {
    pub(crate) wanted: Point<i32, Logical>,
    pub(crate) at: Point<i32, Logical>,
}

pub(super) fn kept_within(
    at: Point<i32, Logical>,
    size: Size<i32, Logical>,
    area: Rect<i32, Logical>,
) -> Point<i32, Logical> {
    let last = area.loc + Point::new((area.size.w - size.w).max(0), (area.size.h - size.h).max(0));
    Point::new(
        at.x.clamp(area.loc.x, last.x),
        at.y.clamp(area.loc.y, last.y),
    )
}

impl WindowsRef<'_> {
    pub(crate) fn asked_spot(
        &self,
        toplevel: ToplevelId,
        size: Size<i32, Logical>,
    ) -> Option<Spot> {
        let position = self.shell.toplevel(toplevel)?.asked_position()?;
        let parent = self.toplevel_parent(toplevel)?;
        let parent = self.windows.desktop.window(parent)?;
        let wanted = parent.geometry().loc + position;
        let middle = wanted + Point::new(size.w / 2, size.h / 2);
        let beneath = self.windows.desktop.output_at(middle.to_f64());
        let at = match beneath.or_else(|| parent.output()) {
            Some(output) => kept_within(wanted, size, self.windows.usable_area(output)),
            None => wanted,
        };
        Some(Spot { wanted, at })
    }
}

impl WindowsCtx<'_> {
    pub(crate) fn position_asked(&mut self, toplevel: ToplevelId) {
        let Some(window) = self.windows.desktop.window_for_toplevel(toplevel) else {
            return;
        };
        let Some(record) = self.windows.desktop.window(window) else {
            return;
        };
        if record.placement() != Placement::Floating || windows_ref!(self).is_dragged(window) {
            return;
        }
        let standing = record.geometry().size;
        let snapped = self.windows.snapped(window);
        let size = snapped.map_or(standing, |snapped| snapped.restore.size);
        let Some(Spot { wanted, at }) = windows_ref!(self).asked_spot(toplevel, size) else {
            return;
        };
        self.shell.placed_toplevel(toplevel, wanted, at);
        if snapped.is_some() {
            self.windows.forget_snap(window);
            self.travel(window, Rect::new(at, size));
        } else {
            self.move_window(window, at);
        }
        self.windows.session_changed();
    }

    pub(crate) fn place_dialogs_of(&mut self, window: WindowId) {
        for dialog in windows_ref!(self).dialogs_of(window) {
            let record = self.windows.desktop.window(dialog);
            if let Some(WindowKind::Xdg(toplevel)) = record.map(|record| record.kind()) {
                self.position_asked(toplevel);
            }
        }
    }

    pub(crate) fn tell_place(&mut self, window: WindowId) {
        if let Some(record) = self.windows.desktop.window(window)
            && record.placement() == Placement::Floating
            && let WindowKind::Xdg(toplevel) = record.kind()
        {
            self.shell.moved_toplevel(toplevel, record.geometry().loc);
        }
    }
}
