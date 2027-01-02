use rikka_compositor_desktop::{Target, WindowId, WindowKind, centred};
use rikka_compositor_geometry::{Logical, Point, Rect, Size};
use rikka_compositor_shell::{ShellRole, ToplevelId, ToplevelStates, shell_role};
use rikka_compositor_surface::SurfaceId;

use crate::context::WindowsCtx;

impl WindowsCtx<'_> {
    pub(crate) fn root_committed(&mut self, root: SurfaceId) {
        let Some(role) = shell_role(self.surfaces, root) else {
            return self.x11_surface_committed(root);
        };
        let Some(target) = self.windows.desktop.target_for_role(role) else {
            return;
        };
        match (target, role) {
            (Target::Window(window), ShellRole::Toplevel(toplevel)) => {
                let committed = self
                    .shell
                    .toplevel(toplevel)
                    .and_then(|state| state.window_geometry())
                    .or_else(|| self.surfaces.bounding_box(root));
                let Some(committed) = committed else {
                    return;
                };
                let filled = self.display_filled_by(window, toplevel);
                let Some(record) = self.windows.desktop.window(window) else {
                    return;
                };
                let at = filled.map_or(record.geometry().loc, |area| {
                    centred(area, committed.size).loc
                });
                let size = record.frame().outer_size(committed.size);
                self.geometry_committed(window, Rect::new(at, size), committed.loc);
            }
            (Target::Popup(popup), _) => self.popup_committed(popup),
            _ => {}
        }
    }

    fn geometry_committed(
        &mut self,
        window: WindowId,
        geometry: Rect<i32, Logical>,
        inset: Point<i32, Logical>,
    ) {
        let Some(record) = self.windows.desktop.window_mut(window) else {
            return;
        };
        let previous = record.geometry();
        record.set_geometry(geometry);
        record.set_inset(inset);
        self.stretched_committed(window);
        let Some(record) = self.windows.desktop.window(window) else {
            return;
        };
        let standing = record.geometry();
        if standing != previous {
            self.rehome_free(window, standing);
            self.windows.session_changed();
        }
    }

    fn display_filled_by(
        &self,
        window: WindowId,
        toplevel: ToplevelId,
    ) -> Option<Rect<i32, Logical>> {
        let configure = self.shell.toplevel(toplevel)?.current()?;
        let output = self.windows.output_of(window)?;
        configure
            .states
            .contains(ToplevelStates::FULLSCREEN)
            .then(|| self.windows.full_area(output))
    }

    fn x11_surface_committed(&mut self, root: SurfaceId) {
        let Some(window) = self
            .windows
            .desktop
            .window_for_surface(root)
            .filter(|window| {
                self.windows
                    .desktop
                    .window(*window)
                    .is_some_and(|record| matches!(record.kind(), WindowKind::X11(_)))
            })
        else {
            return;
        };
        let size = self.surfaces.get(root).and_then(|surface| surface.size());
        let Some(size) = size.filter(|size| size.w > 0 && size.h > 0) else {
            return;
        };
        let Some(record) = self.windows.desktop.window(window) else {
            return;
        };
        let at = record.geometry().loc;
        let size = record.frame().outer_size(Size::new(size.w, size.h));
        self.geometry_committed(window, Rect::new(at, size), Point::zero());
    }
}
