use std::io;

use rikka_wayland_client::wl_buffer::WlBuffer;
use rikka_wayland_client::wl_subsurface::WlSubsurface;
use rikka_wayland_client::wl_surface::WlSurface;
use rikka_wayland_client::wp_viewport::WpViewport;

use super::buffers::Buffers;
use super::pictures::Gallery;
use super::stretch::Stretch;
use super::worker::Globals;
use super::{Contents, Part};
use crate::geometry::Rect;
use crate::windows::Look;

#[derive(Debug)]
pub(super) struct Pane {
    surface: WlSurface,
    placed: WlSubsurface,
    viewport: WpViewport,
    buffers: Buffers,
    area: Rect,
    stretch: Stretch,
    damage: Rect,
}

fn look_of(part: &Part, window: &Look) -> Look {
    match &part.overlay {
        Some(overlay) => overlay.look.clone(),
        None => Look {
            glass: None,
            has_alpha: false,
            ..window.clone()
        },
    }
}

impl Pane {
    pub(super) fn new(globals: &Globals, gallery: &Gallery, parent: &WlSurface) -> Option<Self> {
        let viewporter = globals.viewporter.as_ref()?;
        let surface = globals.compositor.create_surface();
        let nothing = globals.compositor.create_region();
        surface.set_input_region(Some(&nothing));
        nothing.destroy();
        Some(Self {
            placed: gallery.place(&surface, parent),
            viewport: viewporter.get_viewport(&surface),
            surface,
            buffers: Buffers::new(0, 0, false, false),
            area: Rect::default(),
            stretch: Stretch::NONE,
            damage: Rect::default(),
        })
    }

    pub(super) fn surfaces(&self) -> (&WlSubsurface, &WlSurface) {
        (&self.placed, &self.surface)
    }

    pub(super) fn place(
        &mut self,
        area: Rect,
        stretch: Stretch,
        part: &Part,
        window: &Look,
    ) -> bool {
        let is_translucent = look_of(part, window).is_translucent();
        let (width, height) = (area.width(), area.height());
        let fits = self.buffers.is_for(width, height, is_translucent, false);
        if fits && (area, stretch) == (self.area, self.stretch) {
            return false;
        }
        if !fits {
            self.buffers = Buffers::new(width, height, is_translucent, false);
        }
        (self.area, self.stretch) = (area, stretch);
        let shown = stretch.rect(area);
        self.placed.set_position(shown.left, shown.top);
        self.viewport
            .set_destination(shown.width().max(1), shown.height().max(1));
        self.damage(area);
        true
    }

    pub(super) fn damage(&mut self, area: Rect) {
        let area = area.intersection(&self.area);
        if area.is_empty() {
            return;
        }
        let area = area.offset(self.area.origin().negated());
        self.damage = self.damage.union(&area);
        self.buffers.damage(&area);
    }

    pub(super) fn release(&mut self, released: &WlBuffer) -> bool {
        self.buffers.release(released)
    }

    pub(super) fn refresh(
        &mut self,
        globals: &Globals,
        part: &Part,
        window: &Contents,
    ) -> io::Result<bool> {
        if self.damage.is_empty() {
            return Ok(true);
        }
        let (surface, from) = match &part.overlay {
            Some(overlay) => (&overlay.surface, part.client.origin().negated()),
            None => (&window.surface, window.part.origin()),
        };
        let contents = Contents {
            surface: surface.clone(),
            part: self.area.offset(from),
            look: look_of(part, &window.look),
            ..window.clone()
        };
        let filled = self
            .buffers
            .filled(&globals.shm, globals.route(), &contents)?;
        let Some(buffer) = filled else {
            return Ok(false);
        };
        let damage = std::mem::take(&mut self.damage);
        self.surface.attach(Some(&buffer), 0, 0);
        self.surface
            .damage_buffer(damage.left, damage.top, damage.width(), damage.height());
        self.surface.commit();
        Ok(true)
    }
}

impl Drop for Pane {
    fn drop(&mut self) {
        self.viewport.destroy();
        self.placed.destroy();
        self.surface.destroy();
    }
}
