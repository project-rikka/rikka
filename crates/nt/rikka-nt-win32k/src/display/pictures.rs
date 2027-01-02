use std::collections::{HashMap, VecDeque};
use std::os::fd::AsFd as _;
use std::time::{Duration, Instant};

use rikka_nt_graphics::{Coloring, Frame};
use rikka_nt_kernel::subsystem::preferences;
use rikka_wayland::Display;
use rikka_wayland_client::Route;
use rikka_wayland_client::wl_buffer::WlBuffer;
use rikka_wayland_client::wl_subcompositor::WlSubcompositor;
use rikka_wayland_client::wl_subsurface::WlSubsurface;
use rikka_wayland_client::wl_surface::WlSurface;
use rikka_wayland_client::wp_alpha_modifier_surface_v1::WpAlphaModifierSurfaceV1;
use rikka_wayland_client::wp_alpha_modifier_v1::WpAlphaModifierV1;
use rikka_wayland_client::wp_linux_drm_syncobj_manager_v1::WpLinuxDrmSyncobjManagerV1;
use rikka_wayland_client::wp_linux_drm_syncobj_surface_v1::WpLinuxDrmSyncobjSurfaceV1;
use rikka_wayland_client::wp_linux_drm_syncobj_timeline_v1::WpLinuxDrmSyncobjTimelineV1;
use rikka_wayland_client::wp_viewport::WpViewport;
use rikka_wayland_client::zwp_linux_buffer_params_v1::Flags;
use rikka_wayland_client::zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1;

use super::colors::{Colors, Tint};
use super::meter::Meter;
use super::moments::{Awaited, Moments};
use super::stretch::Stretch;
use super::worker::Globals;
use crate::geometry::{Point, Rect};

#[derive(Debug)]
pub(super) struct Gallery {
    subcompositor: WlSubcompositor,
    factory: ZwpLinuxDmabufV1,
    timelines: WpLinuxDrmSyncobjManagerV1,
    dimmers: Option<WpAlphaModifierV1>,
}

#[derive(Debug)]
pub(super) struct Tools<'a> {
    pub(super) gallery: &'a Gallery,
    pub(super) colors: Option<&'a mut Colors>,
    pub(super) moments: &'a mut Moments,
}

pub(super) fn wall_key(window: u32, target: u32) -> u64 {
    u64::from(window) << 32 | u64::from(target)
}

pub(super) fn of_wall_key(key: u64) -> (u32, u32) {
    ((key >> 32) as u32, key as u32)
}

#[derive(Debug)]
struct Hung {
    buffer: WlBuffer,
    timeline: WpLinuxDrmSyncobjTimelineV1,
}

#[derive(Debug)]
pub(super) struct Wall {
    surface: WlSurface,
    placed: WlSubsurface,
    viewport: WpViewport,
    sync: WpLinuxDrmSyncobjSurfaceV1,
    hung: HashMap<u64, Hung>,
    dimmer: Option<WpAlphaModifierSurfaceV1>,
    tint: Tint,
    coloring: Coloring,
    area: Rect,
    client: Point,
    clip: Option<Rect>,
    is_visible: bool,
    opacity: f32,
    window_opacity: f32,
    stretch: Stretch,
    source: Option<[f32; 4]>,
    covered: Option<[f32; 4]>,
    size: Option<[u32; 2]>,
    key: u64,
    awaited: VecDeque<Awaited>,
    is_untold: bool,
    held: VecDeque<Frame>,
    due: Option<Instant>,
    meter: Option<Meter>,
}

impl Gallery {
    pub(super) fn new(display: &Display, route: &Route) -> Option<Self> {
        const LAST_WITH_PLAIN_MODIFIERS: u32 = 3;
        Some(Self {
            subcompositor: display.bind_optional_on(route, 1..=1)?,
            factory: display
                .bind_optional_on(route, LAST_WITH_PLAIN_MODIFIERS..=LAST_WITH_PLAIN_MODIFIERS)?,
            timelines: display.bind_optional_on(route, 1..=1)?,
            dimmers: display.bind_optional_on(route, 1..=1),
        })
    }
}

impl Gallery {
    pub(super) fn place(&self, surface: &WlSurface, parent: &WlSurface) -> WlSubsurface {
        self.subcompositor.get_subsurface(surface, parent)
    }
}

impl Wall {
    pub(super) fn new(
        globals: &Globals,
        gallery: &Gallery,
        parent: &WlSurface,
        key: u64,
    ) -> Option<Self> {
        let viewporter = globals.viewporter.as_ref()?;
        let surface = globals.compositor.create_surface();
        let nothing = globals.compositor.create_region();
        surface.set_input_region(Some(&nothing));
        nothing.destroy();
        let placed = gallery.place(&surface, parent);
        placed.set_desync();
        let meter = preferences()
            .shows_frame_rate
            .then(|| Meter::new(globals, gallery, &surface))
            .flatten();
        Some(Self {
            meter,
            viewport: viewporter.get_viewport(&surface),
            sync: gallery.timelines.get_surface(&surface),
            dimmer: gallery
                .dimmers
                .as_ref()
                .map(|dimmers| dimmers.get_surface(&surface)),
            placed,
            surface,
            hung: HashMap::new(),
            tint: Tint::default(),
            coloring: Coloring::default(),
            area: Rect::default(),
            client: Point::default(),
            clip: None,
            is_visible: true,
            opacity: 1.0,
            window_opacity: 1.0,
            stretch: Stretch::NONE,
            source: None,
            covered: None,
            size: None,
            key,
            awaited: VecDeque::new(),
            is_untold: false,
            held: VecDeque::new(),
            due: None,
        })
    }

    pub(super) fn place(&mut self, area: Rect, stretch: Stretch) -> bool {
        let has_moved = (area, stretch) != (self.area, self.stretch);
        if has_moved {
            (self.area, self.stretch) = (area, stretch);
            self.lay_out();
        }
        has_moved
    }

    fn shown_area(&self) -> Rect {
        self.clip
            .map_or(self.area, |clip| self.area.intersection(&clip))
    }

    fn lay_out(&self) {
        let shown = self.shown_area();
        if let Some(dimmer) = &self.dimmer {
            let is_visible = self.is_visible && !shown.is_empty();
            let opacity = if is_visible {
                self.opacity * self.window_opacity
            } else {
                0.0
            };
            dimmer.set_multiplier((f64::from(opacity) * f64::from(u32::MAX)) as u32);
        }
        if shown.is_empty() {
            return;
        }
        let shown = self.stretch.rect(shown);
        self.placed.set_position(shown.left, shown.top);
        self.viewport
            .set_destination(shown.width().max(1), shown.height().max(1));
        self.crop();
    }

    pub(super) fn set_client(&mut self, corner: Point) {
        self.client = corner;
    }

    pub(super) fn follow_client(&mut self, corner: Point) {
        let by = Point {
            x: corner.x - self.client.x,
            y: corner.y - self.client.y,
        };
        self.client = corner;
        if self.place(self.area.offset(by), self.stretch) {
            self.commit();
        }
    }

    pub(super) fn confine(&mut self, clip: Rect, is_visible: bool) {
        if (self.clip, self.is_visible) != (Some(clip), is_visible) {
            (self.clip, self.is_visible) = (Some(clip), is_visible);
            self.lay_out();
            self.commit();
        }
    }

    pub(super) fn fade(&mut self, window_opacity: f32) {
        if self.window_opacity != window_opacity {
            self.window_opacity = window_opacity;
            self.lay_out();
            self.commit();
        }
    }

    fn commit(&self) {
        if self.size.is_some() {
            self.surface.commit();
        }
    }

    pub(super) fn follow(&mut self, stretch: Stretch) {
        if self.place(self.area, stretch) {
            self.commit();
        }
    }

    pub(super) fn show_part(&mut self, source: [f32; 4], opacity: f32) {
        self.source = Some(source);
        self.opacity = opacity;
        self.lay_out();
        self.commit();
    }

    fn crop(&self) {
        const WHOLE: f64 = -1.0;
        let [x, y, width, height] = match self.shown_source() {
            Some([left, top, right, bottom]) => [left, top, right - left, bottom - top],
            None => [WHOLE; 4],
        };
        self.viewport.set_source(x, y, width, height);
    }

    fn shown_source(&self) -> Option<[f64; 4]> {
        const STEPS: f64 = 256.0;
        const LEAST: f64 = 1.0 / STEPS;
        let down_to_step = |place: f64| (place * STEPS).floor() / STEPS;
        let up_to_step = |place: f64| (place * STEPS).ceil() / STEPS;
        let [width, height] = self.size?.map(f64::from);
        let (area, shown) = (self.area, self.shown_area());
        let part = self.covered.or(self.source);
        if shown.is_empty() || part.is_none() && shown == area {
            return None;
        }
        let part = part.map_or([0.0, 0.0, width, height], |part| part.map(f64::from));
        let [left, top, right, bottom] = part;
        if right > width || bottom > height {
            return None;
        }
        let along = |from: f64, to: f64, inside: i32, len: i32| {
            from + (to - from) * f64::from(inside) / f64::from(len.max(1))
        };
        let across = |x: i32| along(left, right, x - area.left, area.width());
        let down = |y: i32| along(top, bottom, y - area.top, area.height());
        let left = down_to_step(across(shown.left)).clamp(0.0, width - LEAST);
        let top = down_to_step(down(shown.top)).clamp(0.0, height - LEAST);
        let right = up_to_step(across(shown.right)).clamp(left + LEAST, width);
        let bottom = up_to_step(down(shown.bottom)).clamp(top + LEAST, height);
        Some([left, top, right, bottom])
    }

    pub(super) fn surfaces(&self) -> (&WlSubsurface, &WlSurface) {
        (&self.placed, &self.surface)
    }

    pub(super) fn offer(&mut self, tools: &mut Tools<'_>, frame: Frame) {
        const MOST_HELD: usize = 1;
        if let Some(meter) = &mut self.meter {
            meter.count(&self.stretch.rect(self.area));
        }
        if let Some(old) = self.held.pop_back_if(|held| held.is_replaceable) {
            old.pass_over();
        }
        let is_early = !self.awaited.is_empty() || frame.is_replaceable && self.due.is_some();
        self.held.push_back(frame);
        if !is_early {
            self.due = None;
        }
        let kept = if is_early { MOST_HELD } else { 0 };
        while self.held.len() > kept {
            if let Some(frame) = self.held.pop_front() {
                self.hang(tools, frame);
            }
        }
    }

    pub(super) fn hang_due(&mut self, tools: &mut Tools<'_>, now: Instant) -> Option<Instant> {
        if self.due? > now {
            return self.due;
        }
        self.due = None;
        if let Some(frame) = self.held.pop_front() {
            self.hang(tools, frame);
        }
        None
    }

    pub(super) fn tint_again(&mut self, colors: &mut Colors) {
        if colors.tint(&self.surface, &mut self.tint, self.coloring) && self.size.is_some() {
            self.surface.commit();
        }
    }

    fn hang(&mut self, tools: &mut Tools<'_>, frame: Frame) {
        const PICTURES: usize = 8;
        let gallery = tools.gallery;
        let picture = &frame.picture;
        if !self.hung.contains_key(&picture.key) && self.hung.len() >= PICTURES {
            for (_, old) in self.hung.drain() {
                old.buffer.destroy();
                old.timeline.destroy();
            }
        }
        let hung = self.hung.entry(picture.key).or_insert_with(|| {
            let params = gallery.factory.create_params();
            for (index, (offset, stride)) in picture.planes.iter().enumerate() {
                params.add(
                    picture.memory.as_fd(),
                    index as u32,
                    *offset,
                    *stride,
                    (picture.modifier >> 32) as u32,
                    picture.modifier as u32,
                );
            }
            let buffer = params.create_immed(
                picture.width as i32,
                picture.height as i32,
                picture.format,
                Flags::empty(),
            );
            params.destroy();
            Hung {
                buffer,
                timeline: gallery.timelines.import_timeline(picture.timeline.as_fd()),
            }
        });
        let halves = |point: u64| ((point >> 32) as u32, point as u32);
        let (high, low) = halves(frame.ready);
        self.sync.set_acquire_point(&hung.timeline, high, low);
        let (high, low) = halves(frame.free);
        self.sync.set_release_point(&hung.timeline, high, low);
        self.coloring = frame.coloring;
        if let Some(colors) = &mut tools.colors {
            colors.tint(&self.surface, &mut self.tint, frame.coloring);
        }
        self.surface.attach(Some(&hung.buffer), 0, 0);
        self.size = Some([picture.width, picture.height]);
        self.covered = { frame.covered }.map(|covered| covered.map(|edge| edge as f32));
        self.crop();
        self.surface
            .damage_buffer(0, 0, picture.width as i32, picture.height as i32);
        self.surface.frame().set_key(self.key);
        if tools.moments.are_told() {
            let pace = frame.pace.clone();
            tools.moments.ask(&self.surface, pace, frame.number);
        } else {
            self.is_untold = true;
        }
        self.awaited.push_back(Awaited {
            pace: frame.pace,
            number: frame.number,
        });
        self.surface.commit();
    }
}

impl Wall {
    pub(super) fn taken(&mut self, refresh: Duration) {
        const LEAD: Duration = Duration::from_millis(4);
        if self.awaited.len() <= 1 {
            let is_wanted = self.held.front().is_some_and(|held| !held.is_replaceable);
            let pause = if is_wanted {
                Duration::ZERO
            } else {
                refresh.saturating_sub(LEAD)
            };
            self.due = Some(Instant::now() + pause);
        }
        if let Some(awaited) = self.awaited.pop_front() {
            awaited.pace.shown(awaited.number);
            if self.is_untold {
                awaited.pace.seen(awaited.number, None);
            }
        }
    }
}

impl Drop for Wall {
    fn drop(&mut self) {
        self.meter = None;
        for frame in self.held.drain(..) {
            frame.pass_over();
        }
        for (_, hung) in self.hung.drain() {
            hung.buffer.destroy();
            hung.timeline.destroy();
        }
        self.sync.destroy();
        self.tint.destroy();
        if let Some(dimmer) = &self.dimmer {
            dimmer.destroy();
        }
        self.viewport.destroy();
        self.placed.destroy();
        self.surface.destroy();
    }
}
