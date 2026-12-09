use rikka_theme::caption;
use rikka_types::{Point, PointerButton, Rect, ResizeEdge};
use rikka_ui::Event;
use rikka_wayland::Display;
use rikka_wayland_client::Route;
use rikka_wayland_client::wl_buffer::WlBuffer;
use rikka_wayland_client::wl_compositor::WlCompositor;
use rikka_wayland_client::wl_subcompositor::WlSubcompositor;
use rikka_wayland_client::wl_subsurface::WlSubsurface;
use rikka_wayland_client::wl_surface::WlSurface;
use rikka_wayland_client::wp_single_pixel_buffer_manager_v1::WpSinglePixelBufferManagerV1;
use rikka_wayland_client::wp_viewport::WpViewport;
use rikka_wayland_client::wp_viewporter::WpViewporter;

use crate::wayland::configure::Tiled;
use crate::wayland::scale::signed;

const REACH: u32 = caption::RESIZE_REACH as u32;

const CORNER: f32 = caption::RESIZE_REACH + caption::RESIZE_CORNER;

#[derive(Clone, Debug)]
pub(crate) struct BorderKit {
    compositor: WlCompositor,
    subcompositor: WlSubcompositor,
    viewporter: WpViewporter,
    pixels: WpSinglePixelBufferManagerV1,
}

impl BorderKit {
    pub(crate) fn bind(
        display: &Display,
        route: &Route,
        compositor: &WlCompositor,
    ) -> rikka_wayland::Result<BorderKit> {
        Ok(BorderKit {
            compositor: compositor.clone(),
            subcompositor: display.bind_on(route, 1..=1)?,
            viewporter: display.bind_on(route, 1..=1)?,
            pixels: display.bind_on(route, 1..=1)?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Ring {
    pub(crate) around: (u32, u32),
    pub(crate) tiled: Tiled,
}

pub(crate) struct Border {
    surface: WlSurface,
    subsurface: WlSubsurface,
    viewport: WpViewport,
    pixel: WlBuffer,
    ring: Option<Ring>,
    hovered: Option<ResizeEdge>,
}

impl Border {
    pub(crate) fn open(kit: &BorderKit, window: &WlSurface) -> Border {
        let surface = kit.compositor.create_surface();
        let subsurface = kit.subcompositor.get_subsurface(&surface, window);
        subsurface.place_below(window);
        subsurface.set_position(-signed(REACH), -signed(REACH));
        let viewport = kit.viewporter.get_viewport(&surface);
        let pixel = kit.pixels.create_u32_rgba_buffer(0, 0, 0, 0);
        Border {
            surface,
            subsurface,
            viewport,
            pixel,
            ring: None,
            hovered: None,
        }
    }

    pub(crate) fn surface(&self) -> &WlSurface {
        &self.surface
    }

    pub(crate) fn surround(&mut self, ring: Option<Ring>) {
        let was = std::mem::replace(&mut self.ring, ring);
        if was == ring {
            return;
        }
        match ring {
            Some(Ring {
                around: (width, height),
                ..
            }) => {
                if was.is_none() {
                    self.surface.attach(Some(&self.pixel), 0, 0);
                }
                self.viewport
                    .set_destination(signed(width + REACH * 2), signed(height + REACH * 2));
            }
            None => {
                self.surface.attach(None, 0, 0);
                self.hovered = None;
            }
        }
        self.surface.commit();
    }

    pub(crate) fn hovered(&self) -> Option<ResizeEdge> {
        self.hovered
    }

    pub(crate) fn heard(&mut self, event: &Event) -> Option<ResizeEdge> {
        match *event {
            Event::PointerMoved(at) => self.hovered = self.edge_at(at),
            Event::PointerLeft => self.hovered = None,
            Event::PointerPressed {
                button: PointerButton::Primary,
                position,
                ..
            } => return self.edge_at(position),
            _ => {}
        }
        None
    }

    fn edge_at(&self, at: Point) -> Option<ResizeEdge> {
        let Ring {
            around: (width, height),
            tiled,
        } = self.ring?;
        let reach = REACH as f32;
        let beyond = |is_tiled: bool| if is_tiled { reach + CORNER } else { 0.0 };
        let (left, top) = (beyond(tiled.left), beyond(tiled.top));
        let reachable = Rect::new(
            -left,
            -top,
            (width + REACH * 2) as f32 + left + beyond(tiled.right),
            (height + REACH * 2) as f32 + top + beyond(tiled.bottom),
        );
        ResizeEdge::near(reachable, at, reach, CORNER)
    }
}

impl Drop for Border {
    fn drop(&mut self) {
        self.viewport.destroy();
        self.subsurface.destroy();
        self.surface.destroy();
        self.pixel.destroy();
    }
}

impl std::fmt::Debug for Border {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Border")
            .field("ring", &self.ring)
            .field("hovered", &self.hovered)
            .finish_non_exhaustive()
    }
}
