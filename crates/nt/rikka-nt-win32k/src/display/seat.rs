use std::collections::HashMap;
use std::os::fd::{AsFd as _, OwnedFd};
use std::time::{Duration, Instant};

use rikka_wayland::{Display, EventLoop};
use rikka_wayland_client::Route;
use rikka_wayland_client::wl_buffer::WlBuffer;
use rikka_wayland_client::wl_keyboard::{self, KeyState, KeymapFormat, WlKeyboard};
use rikka_wayland_client::wl_pointer::{self, Axis, ButtonState, WlPointer};
use rikka_wayland_client::wl_seat::{self, Capability, WlSeat};
use rikka_wayland_client::wl_shm;
use rikka_wayland_client::wl_surface::WlSurface;
use rikka_wayland_client::wl_touch::{self, WlTouch};
use rikka_wayland_client::wp_pointer_warp_v1::WpPointerWarpV1;
use rikka_wayland_client::wp_viewport::WpViewport;
use rikka_wayland_client::xdg_toplevel::{ResizeEdge, XdgToplevel};
use rikka_wayland_client::zwp_confined_pointer_v1::ZwpConfinedPointerV1;
use rikka_wayland_client::zwp_locked_pointer_v1::ZwpLockedPointerV1;
use rikka_wayland_client::zwp_pointer_constraints_v1::{Lifetime, ZwpPointerConstraintsV1};
use rikka_wayland_client::zwp_relative_pointer_manager_v1::ZwpRelativePointerManagerV1;
use rikka_wayland_client::zwp_relative_pointer_v1::{self, ZwpRelativePointerV1};
use rustix::fs::MemfdFlags;

use super::floating::{Float, OUTSIDE, SCRIM};
use super::stretch::Stretch;
use super::toplevel::Shown;
use super::worker::{Globals, State};
use super::{Edge, Pointer};
use crate::contacts::Fingers;
use crate::geometry::Point;
use crate::input::{self, Hold};

const KEYMAP_LIMIT: u64 = 1 << 22;
const FULL_NOTCH: i32 = 120;
const PIXELS_PER_NOTCH: f64 = 10.0;

#[derive(Clone, Copy, Debug)]
struct Repeat {
    code: u32,
    due: Instant,
}

#[derive(Clone, Copy, Debug)]
struct RepeatRate {
    delay: Duration,
    gap: Duration,
}

#[derive(Debug)]
pub(super) struct Seat {
    seat: Option<WlSeat>,
    pointer: Option<WlPointer>,
    keyboard: Option<WlKeyboard>,
    fingers: Fingers,
    picture: Pointer,
    pointer_surface: WlSurface,
    pointer_viewport: Option<WpViewport>,
    pointer_buffer: Option<WlBuffer>,
    entered: u32,
    pressed: u32,
    hovered: u32,
    focused: u32,
    wheel: [i32; 2],
    has_notches: bool,
    rate: Option<RepeatRate>,
    repeat: Option<Repeat>,
    constraints: Option<ZwpPointerConstraintsV1>,
    warper: Option<WpPointerWarpV1>,
    ways: Option<ZwpRelativePointerManagerV1>,
    held: Option<Held>,
}

#[derive(Debug)]
enum Held {
    Locked(ZwpLockedPointerV1, WlSurface),
    Confined(ZwpConfinedPointerV1),
}

impl Seat {
    pub(super) fn new(display: &Display, route: &Route, globals: &Globals) -> Self {
        let pointer_surface = globals.compositor.via(&Route::discard()).create_surface();
        let viewporter = globals.viewporter.as_ref();
        Self {
            seat: display.bind_optional_on(route, 1..=9),
            pointer: None,
            keyboard: None,
            fingers: Fingers::default(),
            picture: Pointer::Hidden,
            pointer_viewport: viewporter.map(|maker| maker.get_viewport(&pointer_surface)),
            pointer_surface,
            pointer_buffer: None,
            entered: 0,
            pressed: 0,
            hovered: 0,
            focused: 0,
            wheel: [0; 2],
            has_notches: false,
            rate: None,
            repeat: None,
            constraints: display.bind_optional_on(route, 1..=1),
            warper: display.bind_optional_on(route, 1..=1),
            ways: display.bind_optional_on(route, 1..=1),
            held: None,
        }
    }

    pub(super) fn wayland(&self) -> Option<&WlSeat> {
        self.seat.as_ref()
    }

    pub(super) fn grip(&self) -> (u32, u32) {
        (self.hovered, self.pressed)
    }

    pub(super) fn listen(events: &mut EventLoop<State>) {
        events.on::<WlSeat>(|state, seat, event| {
            if let wl_seat::Event::Capabilities { capabilities } = event {
                let devices = &mut state.seat;
                if capabilities.contains(Capability::POINTER) && devices.pointer.is_none() {
                    let pointer = seat.get_pointer();
                    if let Some(ways) = &devices.ways {
                        ways.get_relative_pointer(&pointer);
                    }
                    devices.pointer = Some(pointer);
                }
                if capabilities.contains(Capability::KEYBOARD) && devices.keyboard.is_none() {
                    devices.keyboard = Some(seat.get_keyboard());
                }
                if capabilities.contains(Capability::TOUCH) {
                    devices.fingers.follow(&seat);
                }
            }
        });
        events.on::<WlPointer>(|state, _, event| match event {
            wl_pointer::Event::Button {
                state: Ok(ButtonState::Pressed),
                ..
            } if state.seat.hovered == OUTSIDE => state.pressed_outside(),
            wl_pointer::Event::Button { .. }
            | wl_pointer::Event::AxisValue120 { .. }
            | wl_pointer::Event::Axis { .. }
                if state.seat.hovered == OUTSIDE => {}
            event => state.seat.pointed(&state.globals, &state.windows, event),
        });
        events.on::<WlTouch>(|state, _, event| {
            if let wl_touch::Event::Down { surface, .. } = &event
                && surface.key::<u32>() == Some(OUTSIDE)
            {
                return state.pressed_outside();
            }
            let State { seat, windows, .. } = state;
            seat.fingers.told(event, |window, x, y| {
                let shown = windows.get(&window);
                let stretch = shown.map_or_else(Stretch::usual, |shown| shown.stretch);
                stretch.pixel(x, y)
            });
        });
        events.on::<WlKeyboard>(|state, _, event| state.seat.typed(&state.windows, event));
        events.on::<ZwpRelativePointerV1>(|state, _, event| {
            if let zwp_relative_pointer_v1::Event::RelativeMotion {
                dx,
                dy,
                dx_unaccel,
                dy_unaccel,
                ..
            } = event
            {
                let stretch = state.seat.stretch(&state.windows);
                input::pointer_shifted((dx_unaccel, dy_unaccel), stretch.way((dx, dy)));
            }
        });
    }

    fn stretch(&self, windows: &HashMap<u32, Shown>) -> Stretch {
        let shown = windows.get(&self.hovered);
        shown.map_or_else(Stretch::usual, |shown| shown.stretch)
    }

    fn pointed(
        &mut self,
        globals: &Globals,
        windows: &HashMap<u32, Shown>,
        event: wl_pointer::Event,
    ) {
        match event {
            wl_pointer::Event::Enter {
                serial,
                surface,
                surface_x,
                surface_y,
            } => {
                self.entered = serial;
                self.hovered = surface.key::<u32>().unwrap_or_default();
                if self.hovered == SCRIM {
                    self.hovered = input::WHOLE_SCREEN;
                }
                self.apply_pointer(globals);
                let at = self.stretch(windows).pixel(surface_x, surface_y);
                input::pointer_entered(self.hovered, at);
            }
            wl_pointer::Event::Leave { .. } => {
                self.hovered = 0;
                input::pointer_left();
            }
            wl_pointer::Event::Motion {
                surface_x,
                surface_y,
                ..
            } => {
                let at = self.stretch(windows).pixel(surface_x, surface_y);
                input::pointer_moved(self.hovered, at);
            }
            wl_pointer::Event::Button {
                serial,
                button,
                state,
                ..
            } => {
                let is_pressed = state == Ok(ButtonState::Pressed);
                if is_pressed {
                    self.pressed = serial;
                }
                input::button(button, is_pressed);
            }
            wl_pointer::Event::AxisValue120 { axis, value120 } => {
                self.has_notches = true;
                self.turn(
                    axis.is_ok_and(|axis| axis == Axis::HorizontalScroll),
                    value120,
                );
            }
            wl_pointer::Event::Axis { axis, value, .. } if !self.has_notches => {
                let part = value / PIXELS_PER_NOTCH * f64::from(FULL_NOTCH);
                self.turn(
                    axis.is_ok_and(|axis| axis == Axis::HorizontalScroll),
                    part.round() as i32,
                );
            }
            wl_pointer::Event::Frame => {
                self.has_notches = false;
                let [vertical, horizontal] = std::mem::take(&mut self.wheel);
                if vertical != 0 {
                    input::wheel(-vertical, false);
                }
                if horizontal != 0 {
                    input::wheel(horizontal, true);
                }
            }
            _ => {}
        }
    }

    fn turn(&mut self, is_horizontal: bool, amount: i32) {
        self.wheel[usize::from(is_horizontal)] += amount;
    }

    fn typed(&mut self, windows: &HashMap<u32, Shown>, event: wl_keyboard::Event) {
        match event {
            wl_keyboard::Event::Keymap { format, fd, size } => {
                if format == Ok(KeymapFormat::XkbV1)
                    && let Some(keymap) = read_keymap(fd, size)
                {
                    input::keymap_changed(&keymap);
                }
            }
            wl_keyboard::Event::Enter { surface, .. } => {
                self.focused = surface.key::<u32>().unwrap_or_default();
                if self.focused == SCRIM {
                    let mut floats = windows.values().filter_map(Shown::float);
                    self.focused = floats.find_map(Float::menu_owner).unwrap_or_default();
                }
                tracing::debug!(window = self.focused, "keyboard arrives");
                input::focus_arrived(self.focused);
            }
            wl_keyboard::Event::Leave { .. } => {
                tracing::debug!(window = self.focused, "keyboard leaves");
                self.repeat = None;
                input::focus_left(std::mem::take(&mut self.focused));
            }
            wl_keyboard::Event::Key { key, state, .. } => {
                let is_pressed = matches!(state, Ok(KeyState::Pressed | KeyState::Repeated));
                input::key(key, is_pressed);
                if state == Ok(KeyState::Pressed) {
                    self.repeat = self.rate.map(|rate| Repeat {
                        code: key,
                        due: Instant::now() + rate.delay,
                    });
                } else if self.repeat.is_some_and(|repeat| repeat.code == key) {
                    self.repeat = None;
                }
            }
            wl_keyboard::Event::Modifiers {
                mods_depressed,
                mods_locked,
                ..
            } => {
                input::held_changed(mods_depressed);
                input::locks_changed(mods_locked);
            }
            wl_keyboard::Event::RepeatInfo { rate, delay } => {
                self.rate = (rate > 0).then(|| RepeatRate {
                    delay: Duration::from_millis(delay.max(0) as u64),
                    gap: Duration::from_secs(1) / rate as u32,
                });
            }
            _ => {}
        }
    }

    pub(super) fn repeat_due(&self) -> Option<Instant> {
        self.repeat.map(|repeat| repeat.due)
    }

    pub(super) fn repeat(&mut self, now: Instant) {
        let (Some(repeat), Some(rate)) = (&mut self.repeat, self.rate) else {
            return;
        };
        if repeat.due <= now {
            repeat.due = now + rate.gap;
            input::key(repeat.code, true);
        }
    }

    pub(super) fn forget(&mut self, window: u32) {
        if self.hovered == window {
            self.hovered = 0;
        }
        if self.focused == window {
            self.repeat = None;
        }
    }

    pub(super) fn warp(&self, surface: &WlSurface, at: Point) {
        if let (Some(warper), Some(pointer)) = (&self.warper, &self.pointer) {
            warper.warp_pointer(surface, pointer, at.x.into(), at.y.into(), self.entered);
        }
    }

    pub(super) fn hold(&mut self, globals: &Globals, surface: &WlSurface, hold: Hold, at: Point) {
        match self.held.take() {
            Some(Held::Locked(locked, surface)) => {
                locked.set_cursor_position_hint(at.x.into(), at.y.into());
                surface.commit();
                locked.destroy();
            }
            Some(Held::Confined(confined)) => confined.destroy(),
            None => {}
        }
        let (Some(constraints), Some(pointer)) = (&self.constraints, &self.pointer) else {
            return;
        };
        const LASTING: Lifetime = Lifetime::Persistent;
        self.held = match hold {
            Hold::Free => None,
            Hold::Locked => {
                let locked = constraints.lock_pointer(surface, pointer, None, LASTING);
                Some(Held::Locked(locked, surface.clone()))
            }
            Hold::Confined(area) => {
                let region = globals.compositor.create_region();
                region.add(area.left, area.top, area.width(), area.height());
                let confined =
                    constraints.confine_pointer(surface, pointer, Some(&region), LASTING);
                region.destroy();
                Some(Held::Confined(confined))
            }
        };
        surface.commit();
    }

    pub(super) fn start_move(&self, toplevel: &XdgToplevel) {
        if let Some(seat) = &self.seat {
            toplevel.r#move(seat, self.pressed);
        }
    }

    pub(super) fn start_resize(&self, toplevel: &XdgToplevel, edge: Edge) {
        const HIT_LEFT: u32 = 10;
        let edges = [
            ResizeEdge::Left,
            ResizeEdge::Right,
            ResizeEdge::Top,
            ResizeEdge::TopLeft,
            ResizeEdge::TopRight,
            ResizeEdge::Bottom,
            ResizeEdge::BottomLeft,
            ResizeEdge::BottomRight,
        ];
        let edge = edge
            .checked_sub(HIT_LEFT)
            .and_then(|index| edges.get(index as usize).copied());
        if let (Some(seat), Some(edge)) = (&self.seat, edge) {
            toplevel.resize(seat, self.pressed, edge);
        }
    }

    pub(super) fn set_pointer(&mut self, globals: &Globals, picture: Pointer) {
        if picture != self.picture {
            self.picture = picture;
            if let Some(buffer) = self.pointer_buffer.take() {
                buffer.destroy();
            }
            self.apply_pointer(globals);
        }
    }

    fn apply_pointer(&mut self, globals: &Globals) {
        let Some(pointer) = &self.pointer else {
            return;
        };
        let Pointer::Picture {
            width,
            height,
            hotspot,
            pixels,
        } = &self.picture
        else {
            pointer.set_cursor(self.entered, None, 0, 0);
            return;
        };
        if self.pointer_buffer.is_none() {
            match upload(globals, *width, *height, pixels) {
                Ok(buffer) => self.pointer_buffer = Some(buffer),
                Err(error) => {
                    tracing::warn!(%error, "failed to upload pointer");
                    return;
                }
            }
        }
        self.pointer_surface
            .attach(self.pointer_buffer.as_ref(), 0, 0);
        self.pointer_surface.damage_buffer(0, 0, *width, *height);
        let stretch = Stretch::usual();
        if let Some(viewport) = &self.pointer_viewport {
            let (width, height) = (stretch.side(*width), stretch.side(*height));
            viewport.set_destination(width.max(1), height.max(1));
        }
        self.pointer_surface.commit();
        let hotspot = stretch.point(*hotspot);
        pointer.set_cursor(
            self.entered,
            Some(&self.pointer_surface),
            hotspot.x,
            hotspot.y,
        );
    }
}

fn read_keymap(fd: OwnedFd, size: u32) -> Option<String> {
    use std::os::unix::fs::FileExt as _;

    let mut text = vec![0; u64::from(size).min(KEYMAP_LIMIT) as usize];
    std::fs::File::from(fd).read_exact_at(&mut text, 0).ok()?;
    let end = text.iter().position(|byte| *byte == 0);
    text.truncate(end.unwrap_or(text.len()));
    Some(String::from_utf8_lossy(&text).into_owned())
}

pub(super) fn upload(
    globals: &Globals,
    width: i32,
    height: i32,
    pixels: &[u32],
) -> std::io::Result<WlBuffer> {
    use std::io::Write as _;

    const MEMORY_NAME: &str = "rikka-nt-pointer";
    let memory = rustix::fs::memfd_create(MEMORY_NAME, MemfdFlags::CLOEXEC)?;
    let mut file = std::fs::File::from(memory);
    let bytes: Vec<u8> = pixels
        .iter()
        .flat_map(|pixel| pixel.to_le_bytes())
        .collect();
    file.write_all(&bytes)?;
    let pool = globals
        .shm
        .via(&Route::discard())
        .create_pool(file.as_fd(), bytes.len() as i32);
    let buffer = pool.create_buffer(0, width, height, width * 4, wl_shm::Format::Argb8888);
    pool.destroy();
    Ok(buffer)
}
