use std::collections::BTreeMap;

use rikka_nt_kernel::subsystem::{Keeper, User};
use rikka_nt_measures::caption::{Bar, Button, Buttons, Sizing};

use crate::frame;
use crate::geometry::{Point, Rect};
use crate::input::hand_over;
use crate::position;
use crate::session::Session;
use crate::shell_hooks::shell_news;
use crate::tasks::Task;
use crate::windows::{
    STYLE_CAPTION, STYLE_CHILD, STYLE_MAXIMIZE_BOX, STYLE_MAXIMIZED, STYLE_MINIMIZE_BOX,
    STYLE_POPUP, STYLE_THICK_FRAME, Window,
};
use crate::worlds::World;

pub(crate) const PORT: (&str, Keeper) = ("\\Sessions\\1\\Windows\\DwmApiPort", answer);

pub(crate) mod attribute {
    pub(crate) const FRAME_IS_COMPOSED: u32 = 1;
    pub(crate) const CAPTION_BUTTON_BOUNDS: u32 = 5;
    pub(crate) const FRAME_BOUNDS: u32 = 8;
    pub(crate) const CLOAK: u32 = 17;
    pub(crate) const CLOAKED: u32 = 18;
    pub(super) const ACCENT: u32 = 19;
    pub(super) const FREEZES: u32 = 20;
    pub(super) const HAS_DARK_COLORS: u32 = 26;
    pub(super) const CORNERS: u32 = 27;
    pub(super) const BACKDROP: u32 = 30;
}

pub(crate) const EXTENDED_NO_BITMAP: u32 = 0x0020_0000;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Composition {
    margins: [i32; 4],
    is_clear: bool,
    accent: Accent,
    below: Option<Rect>,
    pointer: Option<Point>,
    values: BTreeMap<u32, u32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Accent {
    state: u32,
    color: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Glass {
    opaque: Rect,
    pub(crate) tint: u32,
    pub(crate) blurred: Option<Rect>,
    pub(crate) corners: Corners,
    bar: Option<Bar>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Corners {
    pub(crate) radius: i32,
    width: i32,
    height: i32,
}

const OPAQUE: u32 = 0xff00_0000;
const HOST_BACKDROP: u32 = 5;

fn scaled(pixel: u32, share: u32) -> u32 {
    let channels = pixel.to_le_bytes();
    u32::from_le_bytes(channels.map(|channel| ((u32::from(channel) * share + 127) / 255) as u8))
}

fn light(color: u32, opacity: u8) -> u32 {
    scaled(color | OPAQUE, opacity.into())
}

impl Corners {
    fn coverage(self, at: Point) -> u32 {
        const EDGE: f32 = 0.5;
        let depth = |at: i32, len: i32| self.radius - at.min(len - 1 - at);
        let (x, y) = (depth(at.x, self.width), depth(at.y, self.height));
        if x <= 0 || y <= 0 {
            return 255;
        }
        let distance = (x as f32 - EDGE).hypot(y as f32 - EDGE);
        let inside = self.radius as f32 - distance + EDGE;
        (inside.clamp(0.0, 1.0) * 255.0).round() as u32
    }
}

impl Glass {
    pub(crate) fn shade(&self, pixel: u32, at: Point) -> u32 {
        let pixel = if self.opaque.contains(at) {
            pixel | OPAQUE
        } else {
            let behind = self.bar.map_or(self.tint, |bar| bar.color(at, self.tint));
            let behind = scaled(behind, 255 - (pixel >> 24));
            let sums = pixel.to_le_bytes().into_iter().zip(behind.to_le_bytes());
            let mut light = [0; 4];
            for (light, (one, other)) in light.iter_mut().zip(sums) {
                *light = one.saturating_add(other);
            }
            u32::from_le_bytes(light)
        };
        match self.corners.coverage(at) {
            255 => pixel,
            coverage => scaled(pixel, coverage),
        }
    }
}

impl Composition {
    fn value(&self, attribute: u32) -> u32 {
        self.values.get(&attribute).copied().unwrap_or_default()
    }

    pub(crate) fn is_cloaked(&self) -> bool {
        self.value(attribute::CLOAK) != 0
    }

    pub(crate) fn show_below(&mut self, area: Option<Rect>) -> bool {
        std::mem::replace(&mut self.below, area) != area
    }

    fn opaque_part(&self, window: &Window) -> Rect {
        let whole = Rect::from_size(0, 0, window.rect.width(), window.rect.height());
        if self.is_see_through(window) {
            return Rect::default();
        }
        if self.margins == [0; 4] {
            return whole;
        }
        let [left, right, top, bottom] = self.margins;
        let corner = window.rect.origin().negated();
        let inner = window
            .client
            .offset(corner)
            .inset(Rect::new(left, top, right, bottom));
        if inner.is_empty() {
            Rect::default()
        } else {
            inner
        }
    }

    fn behind(&self) -> (u32, bool) {
        const MAIN: u32 = 2;
        const TRANSIENT: u32 = 3;
        const TABBED: u32 = 4;
        const GRADIENT: u32 = 1;
        const TRANSPARENT_GRADIENT: u32 = 2;
        const BLURRED: u32 = 3;
        const ACRYLIC: u32 = 4;
        const MAIN_OPACITY: u8 = 0xcc;
        const TRANSIENT_OPACITY: u8 = 0xb3;
        let is_dark = self.value(attribute::HAS_DARK_COLORS) != 0;
        let main = if is_dark { 0x20_2020 } else { 0xf3_f3f3 };
        let transient = if is_dark { 0x2c_2c2c } else { 0xfc_fcfc };
        let [red, green, blue, opacity] = self.accent.color.to_le_bytes();
        let color = u32::from_le_bytes([blue, green, red, 0]);
        match (self.value(attribute::BACKDROP), self.accent.state) {
            (MAIN | TABBED, _) => (light(main, MAIN_OPACITY), true),
            (TRANSIENT, _) => (light(transient, TRANSIENT_OPACITY), true),
            (_, GRADIENT) => (color | OPAQUE, false),
            (_, TRANSPARENT_GRADIENT) => (light(color, opacity), false),
            (_, BLURRED) => (0, true),
            (_, ACRYLIC) => (light(color, opacity), true),
            _ => (0, false),
        }
    }

    fn corners(&self, window: &Window) -> Corners {
        const ROUND: u32 = 2;
        const ROUND_SMALL: u32 = 3;
        let is_popup =
            window.style & STYLE_POPUP != 0 && window.style & STYLE_CAPTION != STYLE_CAPTION;
        let radius = match self.value(attribute::CORNERS) {
            ROUND if is_popup => 8,
            ROUND_SMALL if is_popup => 4,
            _ => 0,
        };
        Corners {
            radius,
            width: window.rect.width(),
            height: window.rect.height(),
        }
    }

    pub(crate) fn is_see_through(&self, window: &Window) -> bool {
        self.shows_through_whole(window) || self.margins.iter().any(|margin| *margin < 0)
    }

    fn shows_through_whole(&self, window: &Window) -> bool {
        self.is_clear || self.accent.state != 0 || window.extended_style & EXTENDED_NO_BITMAP != 0
    }

    fn bar(&self, window: &Window, opaque: Rect) -> Option<Bar> {
        let has_frame =
            window.style & STYLE_THICK_FRAME != 0 || window.style & STYLE_CAPTION == STYLE_CAPTION;
        let is_extended = self.margins != [0; 4];
        if !is_extended
            || !has_frame
            || window.style & STYLE_CHILD != 0
            || self.shows_through_whole(window)
        {
            return None;
        }
        let area = frame::caption_buttons(window);
        let middle = Point {
            x: area.left + area.width() / 2,
            y: area.top + area.height() / 2,
        };
        let is_in_sight = !frame::is_framed(window) && !area.is_empty() && !opaque.contains(middle);
        let sizing = frame::sizing_buttons(window);
        let buttons = is_in_sight.then(|| Buttons {
            area,
            sizing: (sizing != 0).then_some(Sizing {
                can_minimize: sizing & STYLE_MINIMIZE_BOX != 0,
                can_maximize: sizing & STYLE_MAXIMIZE_BOX != 0,
            }),
            is_maximized: window.style & STYLE_MAXIMIZED != 0,
        });
        let hovered = self
            .pointer
            .zip(buttons)
            .and_then(|(pointer, buttons)| buttons.at(within(window, pointer)));
        Some(Bar {
            buttons,
            hovered,
            is_dark: self.value(attribute::HAS_DARK_COLORS) != 0,
            dots: window.dots.0,
        })
    }

    pub(crate) fn glass(&self, window: &Window) -> Option<Glass> {
        let opaque = self.opaque_part(window);
        let corners = self.corners(window);
        let whole = Rect::from_size(0, 0, window.rect.width(), window.rect.height());
        if opaque == whole && corners.radius == 0 {
            return None;
        }
        let (tint, is_blurred) = self.behind();
        let below = self.below.filter(|_| self.accent.state == HOST_BACKDROP);
        Some(Glass {
            opaque,
            tint,
            blurred: if is_blurred { Some(whole) } else { below }
                .filter(|area| opaque.intersection(area) != *area),
            corners,
            bar: self.bar(window, opaque),
        })
    }
}

fn within(window: &Window, point: Point) -> Point {
    Point {
        x: point.x - window.rect.left,
        y: point.y - window.rect.top,
    }
}

fn button_at(handle: u64, physical: Point) -> Option<(Point, Option<Button>)> {
    let session = Session::current().ok()?;
    let windows = session.windows.lock();
    let window = windows.get(windows.resolve(handle as u32)?)?;
    let empty = Rect::from_size(physical.x, physical.y, 0, 0);
    let fineness = session.display.fineness();
    let point = fineness.rect(empty, World::Exact, window.world).origin();
    let buttons = window.composition.glass(window)?.bar?.buttons?;
    Some((point, buttons.at(within(window, point))))
}

fn change(handle: u64, change: impl FnOnce(&mut Composition)) -> bool {
    let Ok(session) = Session::current() else {
        return false;
    };
    let changed = {
        let mut windows = session.windows.lock();
        let Some(handle) = windows.resolve(handle as u32) else {
            return false;
        };
        let Some(window) = windows.get_mut(handle) else {
            return false;
        };
        let before = window.composition.clone();
        change(&mut window.composition);
        let now = &window.composition;
        let is_cloak = before.is_cloaked() != now.is_cloaked();
        (*now != before).then_some((handle, is_cloak))
    };
    if let Some((handle, is_cloak)) = changed {
        if is_cloak {
            hand_over(session, handle, Task::FollowCloak(handle));
        } else {
            position::refresh_look(session, handle);
        }
        rikka_nt_graphics::window_changed(handle.into());
    }
    true
}

pub(crate) fn set(handle: u64, attribute: u32, data: u64, len: u64) -> bool {
    let at = |offset: usize| User::<u32>::new(data + offset as u64).read().ok();
    tracing::debug!(handle, attribute, value = ?at(0), "look of window");
    if attribute == attribute::ACCENT {
        const ACCENT_LEN: u64 = 16;
        const COLOR_AT: usize = 8;
        let accent = (at(0), at(COLOR_AT));
        let (Some(state), Some(color)) = accent else {
            return false;
        };
        return len >= ACCENT_LEN && change(handle, |known| known.accent = Accent { state, color });
    }
    if len < size_of::<u32>() as u64 {
        return false;
    }
    let Some(value) = at(0) else {
        return false;
    };
    let mut before = None;
    let is_set = change(handle, |known| {
        before = known.values.insert(attribute, value);
    });
    let is_thawed = attribute == attribute::FREEZES && value == 0;
    if is_set && is_thawed && before.is_some_and(|before| before != 0) {
        tell_shell(shell_news::THAWED, handle);
    }
    is_set
}

fn tell_shell(news: u64, handle: u64) {
    let Ok(session) = Session::current() else {
        return;
    };
    let window = session.windows.lock().resolve(handle as u32);
    if let Some(window) = window {
        session.shell_hooks.tell_shell(session, news, window);
    }
}

pub(crate) fn value(handle: u64, attribute: u32) -> Option<u32> {
    let session = Session::current().ok()?;
    let windows = session.windows.lock();
    let window = windows.get(windows.resolve(handle as u32)?)?;
    Some(window.composition.value(attribute))
}

fn answer(message: &[u8]) -> Vec<u8> {
    const RESULT_AT: usize = 4;
    const BODY_AT: usize = 8;
    const INVALID_ARGUMENT: u32 = 0x8007_0057;
    let mut answer = message.to_vec();
    answer.resize(message.len().max(BODY_AT), 0);
    let result = match obey(&message[message.len().min(BODY_AT)..], &mut answer) {
        Some(true) => 0,
        Some(false) => INVALID_ARGUMENT,
        None => {
            tracing::debug!(?message, "unknown request to desktop window manager");
            INVALID_ARGUMENT
        }
    };
    answer[RESULT_AT..BODY_AT].copy_from_slice(&result.to_le_bytes());
    answer
}

fn hit_test(handle: u64, at: Point, answer: &mut [u8]) {
    const HIT_AT: usize = 0x34;
    const IS_HANDLED_AT: usize = 0x38;
    const HIT_MINIMIZE: u32 = 8;
    const HIT_MAXIMIZE: u32 = 9;
    const HIT_CLOSE: u32 = 20;
    let (pointer, button) = button_at(handle, at).unzip();
    let button = button.flatten();
    change(handle, |known| {
        known.pointer = pointer.filter(|_| button.is_some())
    });
    let hit = match button {
        Some(Button::Minimize) => HIT_MINIMIZE,
        Some(Button::Maximize) => HIT_MAXIMIZE,
        Some(Button::Close) => HIT_CLOSE,
        None => return,
    };
    if let Some(to) = answer.get_mut(HIT_AT..IS_HANDLED_AT + size_of::<u32>()) {
        let (code, is_handled) = to.split_at_mut(IS_HANDLED_AT - HIT_AT);
        code.copy_from_slice(&hit.to_le_bytes());
        is_handled.copy_from_slice(&1u32.to_le_bytes());
    }
}

fn obey(request: &[u8], answer: &mut [u8]) -> Option<bool> {
    const EXTEND_FRAME: u32 = 0x4000_001a;
    const BLUR_BEHIND: u32 = 0x4000_0022;
    const DEFAULT_PROCEDURE: u32 = 0x4000_0018;
    const POINTER_LEFT: u32 = 0x4000_001b;
    const WM_NCHITTEST: u32 = 0x0084;
    const FLUSH: u32 = 0x8000_000a;
    let word = |at: usize| {
        request
            .get(at..)?
            .first_chunk()
            .map(|bytes| u32::from_le_bytes(*bytes))
    };
    let window = || Some(u64::from(word(4)?) | u64::from(word(8)?) << 32);
    match word(0)? {
        EXTEND_FRAME => {
            let mut margins = [0; 4];
            for (index, margin) in margins.iter_mut().enumerate() {
                *margin = word(12 + index * size_of::<u32>())? as i32;
            }
            tracing::debug!(window = window()?, ?margins, "frame reaches into window");
            Some(change(window()?, |known| known.margins = margins))
        }
        BLUR_BEHIND => {
            const SETS_ENABLED: u32 = 1;
            let (parts, is_enabled) = (word(12)?, word(16)? != 0);
            tracing::debug!(
                window = window()?,
                parts,
                is_enabled,
                "window shows through"
            );
            Some(change(window()?, |known| {
                if parts & SETS_ENABLED != 0 {
                    known.is_clear = is_enabled;
                }
            }))
        }
        FLUSH => {
            rikka_nt_graphics::wait_for_beat();
            Some(true)
        }
        DEFAULT_PROCEDURE => {
            if word(12)? == WM_NCHITTEST {
                let at = Point {
                    x: word(16)? as i32,
                    y: word(20)? as i32,
                };
                hit_test(window()?, at, answer);
            }
            Some(true)
        }
        POINTER_LEFT => {
            change(window()?, |known| known.pointer = None);
            Some(true)
        }
        _ => None,
    }
}
