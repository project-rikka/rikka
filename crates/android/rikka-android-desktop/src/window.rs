use std::collections::HashMap;
use std::os::fd::AsFd as _;
use std::sync::Arc;

use rikka_syncobj::{Handle, RenderNode};
use rikka_types::{CursorShape, OutputScale, TextTarget};
use rikka_wayland::Scaling;
use rikka_wayland_client::wl_buffer::WlBuffer;
use rikka_wayland_client::wl_output;
use rikka_wayland_client::wl_subsurface::WlSubsurface;
use rikka_wayland_client::wl_surface::WlSurface;
use rikka_wayland_client::wp_alpha_modifier_surface_v1::WpAlphaModifierSurfaceV1;
use rikka_wayland_client::wp_linux_drm_syncobj_surface_v1::WpLinuxDrmSyncobjSurfaceV1;
use rikka_wayland_client::wp_linux_drm_syncobj_timeline_v1::WpLinuxDrmSyncobjTimelineV1;
use rikka_wayland_client::wp_viewport::WpViewport;
use rikka_wayland_client::xdg_surface::XdgSurface;
use rikka_wayland_client::xdg_toplevel::XdgToplevel;
use rikka_wayland_client::zxdg_exported_v2::ZxdgExportedV2;
use rikka_wayland_client::zxdg_toplevel_decoration_v1::ZxdgToplevelDecorationV1;

use crate::desktop::Globals;
use crate::fit::Fit;
use crate::{Contents, Dmabuf, Piece, Released, Transform};

const NO_SOURCE: f64 = -1.0;

struct Timeline {
    node: Arc<RenderNode>,
    handle: Handle,
    proxy: WpLinuxDrmSyncobjTimelineV1,
    point: u64,
}

impl Timeline {
    fn new(globals: &Globals) -> Option<Self> {
        let explicit = globals.explicit.as_ref()?;
        let (handle, file) = explicit
            .node
            .timeline()
            .inspect_err(|error| tracing::warn!(%error, "failed to create timeline"))
            .ok()?;
        Some(Self {
            node: Arc::clone(&explicit.node),
            handle,
            proxy: explicit.manager.import_timeline(file.as_fd()),
            point: 0,
        })
    }
}

impl Drop for Timeline {
    fn drop(&mut self) {
        self.proxy.destroy();
        self.node.forget(self.handle);
    }
}

struct Explicit {
    surface: Option<WpLinuxDrmSyncobjSurfaceV1>,
    acquire: Timeline,
    release: Timeline,
}

struct Held {
    point: u64,
    released: Released,
}

struct Layer {
    surface: WlSurface,
    subsurface: WlSubsurface,
    viewport: WpViewport,
    alpha: Option<WpAlphaModifierSurfaceV1>,
    explicit: Option<Explicit>,
    held: Vec<Held>,
    buffers: Vec<(Arc<Dmabuf>, WlBuffer)>,
    color: Option<([f32; 4], WlBuffer)>,
    look: Option<Look>,
}

#[derive(Clone, Copy, PartialEq)]
struct Look {
    target: [i32; 4],
    source: Option<[f64; 4]>,
    transform: Transform,
    alpha: f32,
    is_opaque: bool,
}

pub(crate) struct Window {
    number: u32,
    pub(crate) surface: WlSurface,
    xdg: XdgSurface,
    pub(crate) toplevel: XdgToplevel,
    viewport: WpViewport,
    black: WlBuffer,
    decoration: Option<ZxdgToplevelDecorationV1>,
    layers: HashMap<i32, Layer>,
    order: Vec<i32>,
    leaving: Vec<Layer>,
    waiting: Option<Vec<Piece>>,
    pub(crate) size: (i32, i32),
    kept: Option<(i32, i32)>,
    pub(crate) scale: f64,
    pub(crate) scaling: Scaling,
    exported: Option<ZxdgExportedV2>,
    pub(crate) is_configured: bool,
    pub(crate) is_fixed: bool,
    pub(crate) cursor: CursorShape,
    pub(crate) holds_pointer: bool,
    pub(crate) text: Option<TextTarget>,
}

impl Window {
    pub(crate) fn new(
        globals: &Globals,
        number: i32,
        title: &str,
        app: &str,
        size: (i32, i32),
        kept: Option<(i32, i32)>,
        scale: f64,
    ) -> Self {
        let surface = globals.compositor.create_surface().with_key(number as u32);
        let xdg = globals
            .shell
            .get_xdg_surface(&surface)
            .with_key(number as u32);
        let toplevel = xdg.get_toplevel().with_key(number as u32);
        toplevel.set_title(title);
        toplevel.set_app_id(app);
        let decoration = globals.decorations.as_ref().map(|manager| {
            let decoration = manager.get_toplevel_decoration(&toplevel);
            decoration
                .set_mode(rikka_wayland_client::zxdg_toplevel_decoration_v1::Mode::ServerSide);
            decoration
        });
        let viewport = globals.viewporter.get_viewport(&surface);
        let mut scaling = Scaling::new(globals.scales.as_ref(), &surface, number as u32);
        scaling.set_initial(OutputScale::nearest(scale));
        let exported = globals
            .exporter
            .as_ref()
            .map(|exporter| exporter.export_toplevel(&surface).with_key(number as u32));
        surface.commit();
        Self {
            number: number as u32,
            surface,
            xdg,
            toplevel,
            viewport,
            black: globals.pixels.create_u32_rgba_buffer(0, 0, 0, u32::MAX),
            decoration,
            layers: HashMap::new(),
            order: Vec::new(),
            leaving: Vec::new(),
            waiting: None,
            size,
            kept,
            scale,
            scaling,
            exported,
            is_configured: false,
            is_fixed: false,
            cursor: CursorShape::Default,
            holds_pointer: false,
            text: None,
        }
    }

    pub(crate) fn configure(&mut self, globals: &Globals, serial: u32, size: (i32, i32)) {
        tracing::debug!(self.number, ?size, "window has its size");
        self.xdg.ack_configure(serial);
        let is_first = !self.is_configured;
        self.is_configured = true;
        if is_first || size != self.size {
            self.size = size;
            self.cover();
        }
        match self.waiting.take() {
            Some(pieces) => self.show(globals, pieces),
            None => self.surface.commit(),
        }
    }

    pub(crate) fn resize(&mut self, size: (i32, i32)) -> bool {
        if self.is_fixed || size == self.size {
            return false;
        }
        self.size = size;
        if self.is_configured {
            self.cover();
        }
        true
    }

    pub(crate) fn fit(&self) -> Fit {
        match self.kept {
            Some(pixels) => Fit::within(pixels, self.size),
            None => Fit::whole(self.scale),
        }
    }

    pub(crate) fn pixels(&self) -> (i32, i32) {
        let pixels = |len: i32| (f64::from(len) * self.scale).round() as i32;
        self.kept
            .unwrap_or_else(|| (pixels(self.size.0), pixels(self.size.1)))
    }

    pub(crate) fn keep(&mut self, pixels: (i32, i32)) -> (i32, i32) {
        self.kept = Some(pixels);
        let (width, height) = self.size;
        match (width > height) == (pixels.0 > pixels.1) {
            true => (width, height),
            false => (height, width),
        }
    }

    pub(crate) fn keeps(&self) -> bool {
        self.kept.is_some()
    }

    fn cover(&self) {
        self.surface.attach(Some(&self.black), 0, 0);
        self.surface.damage_buffer(0, 0, i32::MAX, i32::MAX);
        self.viewport
            .set_destination(self.size.0.max(1), self.size.1.max(1));
        self.xdg
            .set_window_geometry(0, 0, self.size.0.max(1), self.size.1.max(1));
    }

    pub(crate) fn show(&mut self, globals: &Globals, pieces: Vec<Piece>) {
        if !self.is_configured {
            let mut pieces = pieces;
            for before in self.waiting.take().into_iter().flatten() {
                let same = pieces.iter_mut().find(|piece| piece.layer == before.layer);
                match (same, before.contents) {
                    (Some(same), contents) if matches!(same.contents, Contents::Unchanged) => {
                        same.contents = contents;
                    }
                    (_, Contents::Buffer { released, .. }) => (released.0)(),
                    _ => {}
                }
            }
            self.waiting = Some(pieces);
            return;
        }
        let fit = self.fit();
        let mut below = self.surface.clone();
        let shown: Vec<_> = pieces.iter().map(|piece| piece.layer).collect();
        let is_in_order = shown == self.order;
        for piece in pieces {
            let number = piece.layer;
            let layer = self
                .layers
                .entry(number)
                .or_insert_with(|| Layer::new(globals, &self.surface));
            layer.show(globals, piece, fit);
            if !is_in_order {
                layer.subsurface.place_above(&below);
            }
            below = layer.surface.clone();
        }
        let gone: Vec<_> = self
            .layers
            .keys()
            .filter(|number| !shown.contains(number))
            .copied()
            .collect();
        for number in gone {
            if let Some(layer) = self.layers.remove(&number) {
                layer.hide();
                self.leaving.push(layer);
            }
        }
        self.order = shown;
        self.surface.commit();
    }

    pub(crate) fn release(&mut self, globals: &Globals) -> bool {
        let mut has_freed = false;
        for layer in self.layers.values_mut().chain(&mut self.leaving) {
            has_freed |= layer.release(globals);
        }
        self.leaving.retain(|layer| !layer.held.is_empty());
        has_freed
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        for piece in self.waiting.take().into_iter().flatten() {
            if let Contents::Buffer { released, .. } = piece.contents {
                (released.0)();
            }
        }
        self.layers.clear();
        self.leaving.clear();
        if let Some(decoration) = self.decoration.take() {
            decoration.destroy();
        }
        if let Some(exported) = self.exported.take() {
            exported.destroy();
        }
        self.toplevel.destroy();
        self.xdg.destroy();
        self.viewport.destroy();
        self.surface.destroy();
        self.black.destroy();
    }
}

impl Layer {
    fn new(globals: &Globals, parent: &WlSurface) -> Self {
        let surface = globals.compositor.create_surface();
        let subsurface = globals.subcompositor.get_subsurface(&surface, parent);
        let nothing = globals.compositor.create_region();
        surface.set_input_region(Some(&nothing));
        nothing.destroy();
        let explicit = globals.explicit.is_some().then_some(()).and_then(|()| {
            Some(Explicit {
                acquire: Timeline::new(globals)?,
                release: Timeline::new(globals)?,
                surface: None,
            })
        });
        Self {
            viewport: globals.viewporter.get_viewport(&surface),
            alpha: globals
                .alpha
                .as_ref()
                .map(|alpha| alpha.get_surface(&surface)),
            surface,
            subsurface,
            explicit,
            held: Vec::new(),
            buffers: Vec::new(),
            color: None,
            look: None,
        }
    }

    fn wayland_buffer(&mut self, globals: &Globals, dmabuf: &Arc<Dmabuf>) -> WlBuffer {
        const KEPT: usize = 8;
        let known = self
            .buffers
            .iter()
            .find(|(known, _)| Arc::ptr_eq(known, dmabuf));
        if let Some((_, buffer)) = known {
            return buffer.clone();
        }
        let parameters = globals.dmabuf.create_params();
        let [high, low] = [(dmabuf.modifier >> 32) as u32, dmabuf.modifier as u32];
        for (index, plane) in dmabuf.planes.iter().enumerate() {
            let file = dmabuf.file.as_fd();
            parameters.add(file, index as u32, plane.offset, plane.stride, high, low);
        }
        let buffer = parameters.create_immed(
            dmabuf.width as i32,
            dmabuf.height as i32,
            dmabuf.fourcc,
            rikka_wayland_client::zwp_linux_buffer_params_v1::Flags::empty(),
        );
        parameters.destroy();
        if self.buffers.len() == KEPT {
            self.buffers.remove(0).1.destroy();
        }
        self.buffers.push((Arc::clone(dmabuf), buffer.clone()));
        buffer
    }

    fn show(&mut self, globals: &Globals, piece: Piece, fit: Fit) {
        let look = Look {
            target: fit.place(piece.target),
            source: piece.source,
            transform: piece.transform,
            alpha: piece.alpha,
            is_opaque: piece.is_opaque,
        };
        let is_same = self.look == Some(look);
        let has_new_contents = match &piece.contents {
            Contents::Unchanged => false,
            Contents::Color(color) => self.color.as_ref().is_none_or(|(own, _)| own != color),
            Contents::Buffer { .. } => true,
        };
        if is_same && !has_new_contents {
            return;
        }
        let mut before = None;
        if !is_same {
            self.wear(globals, look);
        }
        match piece.contents {
            Contents::Unchanged => {}
            Contents::Color(_) if !has_new_contents => {}
            Contents::Color(color) => {
                let [red, green, blue, alpha] = color.map(whole_of);
                let pixel = globals
                    .pixels
                    .create_u32_rgba_buffer(red, green, blue, alpha);
                self.surface.attach(Some(&pixel), 0, 0);
                before = self.color.replace((color, pixel));
                if let Some(synced) = self.explicit.as_mut().and_then(|own| own.surface.take()) {
                    synced.destroy();
                }
                self.surface.damage_buffer(0, 0, i32::MAX, i32::MAX);
            }
            Contents::Buffer {
                buffer,
                acquire,
                released,
            } => {
                before = self.color.take();
                let shown = self.wayland_buffer(globals, &buffer);
                self.surface.attach(Some(&shown), 0, 0);
                self.surface.damage_buffer(0, 0, i32::MAX, i32::MAX);
                if let (None, Some(acquire)) = (&self.explicit, &acquire) {
                    let _ = rikka_syncobj::written_by(buffer.file.as_fd(), acquire.as_fd());
                }
                let point = self.mark(globals, acquire);
                self.held.push(Held { point, released });
            }
        }
        self.surface.commit();
        if let Some((_, pixel)) = before {
            pixel.destroy();
        }
    }

    fn wear(&mut self, globals: &Globals, look: Look) {
        let [left, top, width, height] = look.target;
        self.subsurface.set_position(left, top);
        self.viewport.set_destination(width.max(1), height.max(1));
        let [x, y, across, down] = look.source.unwrap_or([NO_SOURCE; 4]);
        self.viewport.set_source(x, y, across, down);
        self.surface.set_buffer_transform(turned(look.transform));
        if let Some(alpha) = &self.alpha {
            alpha.set_multiplier(whole_of(look.alpha));
        }
        let region = look.is_opaque.then(|| {
            let region = globals.compositor.create_region();
            region.add(0, 0, width, height);
            region
        });
        self.surface.set_opaque_region(region.as_ref());
        if let Some(region) = region {
            region.destroy();
        }
        self.look = Some(look);
    }

    fn mark(&mut self, globals: &Globals, acquire: Option<std::os::fd::OwnedFd>) -> u64 {
        let (Some(own), Some(device)) = (&mut self.explicit, &globals.explicit) else {
            return 0;
        };
        own.acquire.point += 1;
        own.release.point += 1;
        let (handle, point) = (own.acquire.handle, own.acquire.point);
        let signaled = match &acquire {
            Some(fence) => device.node.signal_after(handle, point, fence.as_fd()),
            None => device.node.signal(handle, point),
        };
        if let Err(error) = signaled {
            tracing::warn!(%error, "failed to pass fence on");
            let _ = device.node.signal(handle, point);
        }
        let split = |point: u64| ((point >> 32) as u32, point as u32);
        let (high, low) = split(point);
        let synced = own
            .surface
            .get_or_insert_with(|| device.manager.get_surface(&self.surface));
        synced.set_acquire_point(&own.acquire.proxy, high, low);
        let (high, low) = split(own.release.point);
        synced.set_release_point(&own.release.proxy, high, low);
        let event = globals.woken.as_fd();
        if let Err(error) = device
            .node
            .notify(own.release.handle, own.release.point, event)
        {
            tracing::warn!(%error, "failed to wait for release");
        }
        own.release.point
    }

    fn release(&mut self, globals: &Globals) -> bool {
        let reached = |held: &Held| match (&self.explicit, &globals.explicit) {
            (Some(own), Some(device)) => device
                .node
                .is_signaled(own.release.handle, held.point)
                .unwrap_or(true),
            _ => true,
        };
        let last = self.held.len().saturating_sub(1);
        let mut kept = Vec::new();
        let mut freed = Vec::new();
        for (index, held) in self.held.drain(..).enumerate() {
            let is_free = match self.explicit {
                Some(_) => reached(&held),
                None => index != last,
            };
            if is_free {
                freed.push(held)
            } else {
                kept.push(held)
            }
        }
        self.held = kept;
        let has_freed = !freed.is_empty();
        for held in freed {
            (held.released.0)();
        }
        has_freed
    }

    fn hide(&self) {
        self.surface.attach(None, 0, 0);
        self.surface.commit();
    }
}

impl Drop for Layer {
    fn drop(&mut self) {
        for held in self.held.drain(..) {
            (held.released.0)();
        }
        for (_, buffer) in self.buffers.drain(..) {
            buffer.destroy();
        }
        if let Some((_, pixel)) = self.color.take() {
            pixel.destroy();
        }
        if let Some(synced) = self.explicit.take().and_then(|explicit| explicit.surface) {
            synced.destroy();
        }
        if let Some(alpha) = self.alpha.take() {
            alpha.destroy();
        }
        self.viewport.destroy();
        self.subsurface.destroy();
        self.surface.destroy();
    }
}

fn whole_of(part: f32) -> u32 {
    (f64::from(part.clamp(0.0, 1.0)) * f64::from(u32::MAX)) as u32
}

fn turned(transform: Transform) -> wl_output::Transform {
    match transform {
        Transform::Normal => wl_output::Transform::Normal,
        Transform::Turned90 => wl_output::Transform::_90,
        Transform::Turned180 => wl_output::Transform::_180,
        Transform::Turned270 => wl_output::Transform::_270,
        Transform::Flipped => wl_output::Transform::Flipped,
        Transform::Flipped90 => wl_output::Transform::Flipped90,
        Transform::Flipped180 => wl_output::Transform::Flipped180,
        Transform::Flipped270 => wl_output::Transform::Flipped270,
    }
}
