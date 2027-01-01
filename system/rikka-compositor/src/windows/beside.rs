use rikka_compositor_desktop::{Placement, WindowId, WindowKind};
use rikka_compositor_geometry::{Logical, Point, Rect, Size};
use rikka_compositor_shell::ToplevelId;

use crate::context::{WindowsCtx, WindowsRef, windows_ref};

fn kept_within(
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
    ) -> Option<Point<i32, Logical>> {
        let position = self.shell.toplevel(toplevel)?.position()?;
        let parent = self.toplevel_parent(toplevel)?;
        let parent = self.windows.desktop.window(parent)?;
        let at = parent.geometry().loc + position;
        let middle = at + Point::new(size.w / 2, size.h / 2);
        let beneath = self.windows.desktop.output_at(middle.to_f64());
        let beneath = beneath.or_else(|| parent.output());
        Some(beneath.map_or(at, |output| {
            kept_within(at, size, self.windows.usable_area(output))
        }))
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
        let stays =
            record.placement() != Placement::Floating || windows_ref!(self).is_dragged(window);
        let size = record.geometry().size;
        match windows_ref!(self)
            .asked_spot(toplevel, size)
            .filter(|_| !stays)
        {
            Some(at) => self.move_window(window, at),
            None => self.tell_position(window),
        }
    }

    pub(crate) fn place_those_around(&mut self, window: WindowId) {
        self.tell_position(window);
        for dialog in windows_ref!(self).dialogs_of(window) {
            let record = self.windows.desktop.window(dialog);
            if let Some(WindowKind::Xdg(toplevel)) = record.map(|record| record.kind()) {
                self.position_asked(toplevel);
            }
        }
    }

    pub(crate) fn tell_positions_around(&mut self, window: WindowId) {
        self.tell_position(window);
        for dialog in windows_ref!(self).dialogs_of(window) {
            self.tell_position(dialog);
        }
    }

    fn tell_position(&mut self, window: WindowId) {
        let parent = windows_ref!(self).parent_window(window);
        let desktop = &self.windows.desktop;
        let record = desktop.window(window);
        let parent = parent.and_then(|parent| desktop.window(parent));
        if let (Some(record), Some(parent)) = (record, parent)
            && let WindowKind::Xdg(toplevel) = record.kind()
        {
            let position = record.geometry().loc - parent.geometry().loc;
            self.shell.tell_position(toplevel, position);
        }
    }
}
