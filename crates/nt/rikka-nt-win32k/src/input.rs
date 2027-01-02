use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use rikka_nt_kernel::subsystem::person_language;
use rikka_nt_measures::key::{HELD, TOGGLED};
use rikka_nt_shared::{Mutex, Private};

use crate::foreign::{ForeignKeymap, Stroke};
use crate::geometry::{Point, Rect};
use crate::keyboard::{
    AMERICAN, KeyStates, Layout, ScanCode, VK_CAPITAL, VK_CONTROL, VK_F10, VK_MENU, VK_NUMLOCK,
    VK_PACKET, VK_SHIFT, identifier_in, layout_for,
};
use crate::layout::server_info;
use crate::low_level::{self, Action};
use crate::messages::{
    Input, Message, WM_KEYDOWN, WM_KEYUP, WM_MOUSEMOVE, WM_SYSKEYDOWN, WM_SYSKEYUP, milliseconds,
};
use crate::mouse::MouseInput;
use crate::raw::{self, DeviceKind, KeyReport, KnownGamepads, MouseReport, Report, Subscriptions};
use crate::session::Session;
use crate::tasks::Task;
use crate::threads::ThreadState;

const LEFT_BUTTON: u32 = 0x110;
const RIGHT_BUTTON: u32 = 0x111;
const MIDDLE_BUTTON: u32 = 0x112;
const SIDE_BUTTON: u32 = 0x113;
const EXTRA_BUTTON: u32 = 0x114;

pub(crate) const WM_LBUTTONDOWN: u32 = 0x0201;
pub(crate) const WM_RBUTTONDOWN: u32 = 0x0204;
const WM_MBUTTONDOWN: u32 = 0x0207;
pub(crate) const WM_MOUSEWHEEL: u32 = 0x020a;
const WM_XBUTTONDOWN: u32 = 0x020b;
pub(crate) const WM_MOUSEHWHEEL: u32 = 0x020e;

const CAPS_LOCK_BIT: u32 = 1 << 1;
const NUM_LOCK_BIT: u32 = 1 << 4;

const KEY_WAS_DOWN: u32 = 1 << 30;
const KEY_IS_UP: u32 = 1 << 31;
const ALT_IS_DOWN: u32 = 1 << 29;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Configured {
    pub(crate) size: Option<(i32, i32)>,
    pub(crate) is_maximized: bool,
    pub(crate) is_active: bool,
    pub(crate) is_fullscreen: bool,
    pub(crate) serial: u32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Hotkey {
    pub(crate) window: u32,
    pub(crate) thread: u32,
    pub(crate) identifier: i32,
    pub(crate) modifiers: u32,
    pub(crate) key: u8,
    pub(crate) repeats: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Hold {
    #[default]
    Free,
    Confined(Rect),
    Locked,
}

#[derive(Clone, Copy, Debug)]
struct Call {
    at: Point,
    entered: Option<Point>,
}

#[derive(Debug)]
struct Devices {
    keys: KeyStates,
    layout: Option<Arc<Layout>>,
    pointer: Point,
    surface: u32,
    call: Option<Call>,
    trail: VecDeque<(Point, u32)>,
    confines: Option<Rect>,
    is_placed: bool,
    hold: Hold,
    rest: [(f64, f64); 2],
    hotkeys: Vec<Hotkey>,
}

static FOREIGN: Mutex<Option<ForeignKeymap>> = Mutex::new(None);

#[derive(Debug)]
pub(crate) struct InputState {
    devices: Mutex<Devices>,
    pub(crate) subscriptions: Subscriptions,
    pub(crate) gamepads: KnownGamepads,
}

impl Devices {
    fn note_pointer(&mut self, point: Point) {
        const MOST: usize = 64;
        self.pointer = point;
        self.trail.truncate(MOST - 1);
        self.trail.push_front((point, milliseconds()));
    }

    fn whole(rest: &mut (f64, f64), way: (f64, f64)) -> (i32, i32) {
        let (x, y) = (rest.0 + way.0, rest.1 + way.1);
        let whole = (x.trunc(), y.trunc());
        *rest = (x - whole.0, y - whole.1);
        (whole.0 as i32, whole.1 as i32)
    }
}

impl InputState {
    pub(crate) fn new() -> Self {
        Self {
            devices: Mutex::new(Devices {
                keys: [0; 256],
                layout: None,
                pointer: Point::default(),
                surface: 0,
                call: None,
                trail: VecDeque::new(),
                confines: None,
                is_placed: false,
                hold: Hold::Free,
                rest: Default::default(),
                hotkeys: Vec::new(),
            }),
            subscriptions: Subscriptions::default(),
            gamepads: KnownGamepads::default(),
        }
    }

    pub(crate) fn pointer(&self) -> Point {
        self.devices.lock().pointer
    }

    pub(crate) fn surface(&self) -> u32 {
        self.devices.lock().surface
    }

    pub(crate) fn called_at(&self) -> Option<Point> {
        self.devices.lock().call.map(|call| call.at)
    }

    pub(crate) fn call_from_taskbar(&self, at: Point) {
        let mut devices = self.devices.lock();
        devices.note_pointer(at);
        devices.call = Some(Call { at, entered: None });
    }

    fn end_call(&self) {
        let mut devices = self.devices.lock();
        if let Some(entered) = devices.call.take().and_then(|call| call.entered) {
            devices.note_pointer(entered);
        }
    }

    pub(crate) fn trail(&self) -> Vec<(Point, u32)> {
        self.devices.lock().trail.iter().copied().collect()
    }

    pub(crate) fn place_pointer(&self, session: &Session, point: Point) {
        let is_hidden = !session.cursors.is_visible();
        let (surface, hold) = {
            let mut devices = self.devices.lock();
            let area = devices.confines.unwrap_or(session.screen());
            devices.note_pointer(clamped(point, area));
            devices.is_placed |= is_hidden;
            (devices.surface, devices.hold)
        };
        self.hold(session);
        if hold == Hold::Free && !is_hidden && surface != 0 {
            let origin = session.windows.lock().shown_origin(surface);
            let origin = origin.unwrap_or_default();
            let inside = Point {
                x: point.x - origin.x,
                y: point.y - origin.y,
            };
            session.display.warp(surface, inside);
        } else {
            point_at(session, WM_MOUSEMOVE, 0);
        }
    }

    pub(crate) fn place_over(&self, session: &Session, window: u32, point: Point) {
        let surface = session.windows.lock().top_level(window);
        {
            let mut devices = self.devices.lock();
            devices.surface = surface;
            devices.call = None;
            devices.note_pointer(point);
        }
        point_at(session, WM_MOUSEMOVE, 0);
    }

    pub(crate) fn confine(&self, session: &Session, area: Option<Rect>) {
        let screen = session.screen();
        let area = area
            .map(|area| area.intersection(&screen))
            .filter(|area| *area != screen && !area.is_empty());
        {
            let mut devices = self.devices.lock();
            devices.confines = area;
            if let Some(area) = area {
                devices.pointer = clamped(devices.pointer, area);
            }
        }
        self.hold(session);
    }

    pub(crate) fn confines(&self) -> Option<Rect> {
        self.devices.lock().confines
    }

    pub(crate) fn hold(&self, session: &Session) {
        let is_visible = session.cursors.is_visible();
        let window = {
            let windows = session.windows.lock();
            let window = windows.foreground;
            let origin = windows.shown_origin(window);
            origin.map(|origin| (window, origin))
        };
        let Some((window, origin)) = window else {
            return;
        };
        let (hold, at) = {
            let mut devices = self.devices.lock();
            devices.is_placed &= !is_visible;
            let hold = match devices.confines {
                _ if devices.is_placed => Hold::Locked,
                Some(_) if !is_visible => Hold::Locked,
                Some(area) => Hold::Confined(area.offset(origin.negated())),
                None => Hold::Free,
            };
            if devices.hold == hold {
                return;
            }
            devices.hold = hold;
            let at = Point {
                x: devices.pointer.x - origin.x,
                y: devices.pointer.y - origin.y,
            };
            (hold, at)
        };
        session.display.hold(window, hold, at);
    }

    fn let_go(&self) {
        let mut devices = self.devices.lock();
        devices.hold = Hold::Free;
        devices.is_placed = false;
        devices.confines = None;
    }

    pub(crate) fn add_hotkey(&self, hotkey: Hotkey) -> bool {
        let mut devices = self.devices.lock();
        let is_taken = devices.hotkeys.iter().any(|known| {
            let is_same_name = (known.window, known.thread, known.identifier)
                == (hotkey.window, hotkey.thread, hotkey.identifier);
            !is_same_name && (known.modifiers, known.key) == (hotkey.modifiers, hotkey.key)
        });
        if !is_taken {
            devices.hotkeys.retain(|known| {
                (known.window, known.thread, known.identifier)
                    != (hotkey.window, hotkey.thread, hotkey.identifier)
            });
            devices.hotkeys.push(hotkey);
        }
        !is_taken
    }

    pub(crate) fn remove_hotkey(&self, window: u32, thread: u32, identifier: i32) -> bool {
        let mut devices = self.devices.lock();
        let before = devices.hotkeys.len();
        devices.hotkeys.retain(|known| {
            (known.window, known.identifier) != (window, identifier)
                || window == 0 && known.thread != thread
        });
        devices.hotkeys.len() < before
    }

    pub(crate) fn forget_thread(&self, thread: u32) {
        let mut devices = self.devices.lock();
        devices.hotkeys.retain(|known| known.thread != thread);
    }

    pub(crate) fn keys(&self) -> KeyStates {
        self.devices.lock().keys
    }

    pub(crate) fn layout(&self) -> Option<Arc<Layout>> {
        let mut devices = self.devices.lock();
        if devices.layout.is_none() {
            let (name, language) = AMERICAN;
            let language = identifier_in(language, person_language());
            devices.layout = Layout::load(name, language).map(Arc::new);
        }
        devices.layout.clone()
    }
}

fn clamped(point: Point, area: Rect) -> Point {
    Point {
        x: point.x.clamp(area.left, (area.right - 1).max(area.left)),
        y: point.y.clamp(area.top, (area.bottom - 1).max(area.top)),
    }
}

fn session() -> Option<&'static Session> {
    Session::current().ok()
}

pub(crate) fn hand_over(session: &Session, window: u32, task: Task) {
    let owner = session
        .windows
        .lock()
        .get(window)
        .map(|window| window.thread);
    if let Some(thread) = owner.and_then(|owner| session.threads.get(owner)) {
        thread.queue.post_task(task);
    }
}

pub(super) fn configured(window: u32, configured: Configured) {
    let _shared = Private::leave();
    if let Some(session) = session() {
        hand_over(session, window, Task::Configured(window, configured));
    }
}

pub(super) fn window_moved(window: u32, from: Point, by: Point) {
    let _shared = Private::leave();
    if let Some(session) = session() {
        hand_over(session, window, Task::Moved { window, from, by });
    }
}

pub(super) fn close_requested(window: u32) {
    let _shared = Private::leave();
    if let Some(session) = session() {
        hand_over(session, window, Task::Close(window));
    }
}

pub(super) fn popup_dismissed(window: u32) {
    let _shared = Private::leave();
    if let Some(session) = session() {
        hand_over(session, window, Task::Dismissed(window));
    }
}

pub(super) fn display_lost() {
    let _shared = Private::leave();
    if let Some(session) = session() {
        let tops = session.windows.lock().top_levels();
        for window in tops {
            hand_over(session, window, Task::Close(window));
        }
    }
}

pub(crate) fn deliver(session: &Session, window: u32, input: Input) {
    session.shared.put(server_info::LAST_INPUT, milliseconds());
    let owner = session
        .windows
        .lock()
        .get(window)
        .map(|window| window.thread);
    if let Some(thread) = owner.and_then(|owner| session.threads.get(owner)) {
        thread.queue.post_input(input);
    }
}

fn button_state(keys: &KeyStates) -> u32 {
    const HOLDERS: [(u8, u32); 7] = [
        (0x01, 0x01),
        (0x02, 0x02),
        (VK_SHIFT, 0x04),
        (VK_CONTROL, 0x08),
        (0x04, 0x10),
        (0x05, 0x20),
        (0x06, 0x40),
    ];
    HOLDERS
        .iter()
        .filter(|(key, _)| keys[usize::from(*key)] & HELD != 0)
        .fold(0, |state, (_, bit)| state | bit)
}

pub(crate) fn held_buttons(session: &Session) -> u32 {
    button_state(&session.input.devices.lock().keys)
}

pub(crate) fn release_button_of(thread: &ThreadState) {
    press(&mut thread.keys.lock(), 0x01, false);
}

pub(crate) fn note_pointer(session: &Session, at: Point) {
    session.input.devices.lock().note_pointer(at);
}

pub(crate) fn release_button(session: &Session) {
    press(&mut session.input.devices.lock().keys, 0x01, false);
}

pub(crate) fn point_at(session: &Session, number: u32, data: u16) {
    if session.input.subscriptions.is_exclusive(DeviceKind::Mouse) {
        return;
    }
    let (point, surface, keys) = {
        let devices = session.input.devices.lock();
        (devices.pointer, devices.surface, devices.keys)
    };
    let target = {
        let windows = session.windows.lock();
        let around = match surface {
            0 => windows.foreground,
            surface => surface,
        };
        match windows.attention_around(around).capture {
            0 => around,
            capture => capture,
        }
    };
    let input = MouseInput {
        surface,
        number,
        wide: u64::from(data) << 16 | u64::from(button_state(&keys)),
        point,
        keys: Box::new(keys),
    };
    deliver(session, target, Input::Mouse(input));
}

pub(super) const WHOLE_SCREEN: u32 = u32::MAX;

pub(super) fn pointer_entered(surface: u32, at: Point) {
    follow_pointer(surface, at, true);
}

pub(super) fn pointer_moved(surface: u32, at: Point) {
    follow_pointer(surface, at, false);
}

fn follow_pointer(surface: u32, at: Point, is_entering: bool) {
    let _shared = Private::leave();
    let Some(session) = session() else {
        return;
    };
    let place = if surface == WHOLE_SCREEN {
        Some((Point::default(), true))
    } else {
        let windows = session.windows.lock();
        let origin = windows.shown_origin(surface);
        origin.map(|origin| (origin, windows.stands_on_desktop(surface)))
    };
    let Some((origin, is_on_desktop)) = place else {
        return;
    };
    let at = Point {
        x: origin.x + at.x,
        y: origin.y + at.y,
    };
    {
        let mut devices = session.input.devices.lock();
        devices.surface = if surface == WHOLE_SCREEN { 0 } else { surface };
        if devices.hold == Hold::Locked {
            return;
        }
        if !is_on_desktop {
            if is_entering && let Some(call) = &mut devices.call {
                call.entered = Some(at);
                return;
            }
            devices.call = None;
        }
        devices.note_pointer(at);
    }
    low_level::enter(session, Action::Motion { at }, false);
    point_at(session, WM_MOUSEMOVE, 0);
}

pub(super) fn pointer_shifted(measured: (f64, f64), way: (f64, f64)) {
    let _shared = Private::leave();
    let Some(session) = session() else {
        return;
    };
    let (told, has_moved) = {
        let mut devices = session.input.devices.lock();
        let told = Devices::whole(&mut devices.rest[0], measured);
        let way = Devices::whole(&mut devices.rest[1], way);
        let is_locked = devices.hold == Hold::Locked;
        if is_locked && way != (0, 0) {
            let area = devices.confines.unwrap_or(session.screen());
            let at = Point {
                x: devices.pointer.x + way.0,
                y: devices.pointer.y + way.1,
            };
            devices.note_pointer(clamped(at, area));
        }
        (told, is_locked && way != (0, 0))
    };
    if told != (0, 0) {
        raw::report(session, Report::Mouse(MouseReport::moved(told.0, told.1)));
    }
    if has_moved {
        let at = session.input.pointer();
        low_level::enter(session, Action::Motion { at }, false);
        point_at(session, WM_MOUSEMOVE, 0);
    }
}

pub(super) fn pointer_left() {
    let _shared = Private::leave();
    if let Some(session) = session() {
        {
            let mut devices = session.input.devices.lock();
            devices.surface = 0;
            if let Some(call) = &mut devices.call {
                call.entered = None;
            }
        }
        if let Some(left) = session.threads.point(0) {
            left.queue.post_input(Input::PointerLeft);
        }
    }
}

pub(super) fn button(code: u32, is_pressed: bool) {
    let _shared = Private::leave();
    let button = match code {
        LEFT_BUTTON => Button::Left,
        RIGHT_BUTTON => Button::Right,
        MIDDLE_BUTTON => Button::Middle,
        SIDE_BUTTON => Button::Side,
        EXTRA_BUTTON => Button::Extra,
        code => {
            tracing::debug!(code, "unknown mouse button");
            return;
        }
    };
    if let Some(session) = session() {
        if is_pressed {
            session.input.end_call();
        }
        low_level::enter(session, Action::Button { button, is_pressed }, false);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Button {
    Left,
    Right,
    Middle,
    Side,
    Extra,
}

impl Button {
    pub(crate) fn message(self, is_pressed: bool) -> u32 {
        let down = match self {
            Self::Left => WM_LBUTTONDOWN,
            Self::Right => WM_RBUTTONDOWN,
            Self::Middle => WM_MBUTTONDOWN,
            Self::Side | Self::Extra => WM_XBUTTONDOWN,
        };
        if is_pressed { down } else { down + 1 }
    }

    pub(crate) fn data(self) -> u16 {
        match self {
            Self::Side => 1,
            Self::Extra => 2,
            Self::Left | Self::Right | Self::Middle => 0,
        }
    }
}

pub(crate) fn press_button(session: &Session, button: Button, is_pressed: bool) {
    let (key, reported) = match button {
        Button::Left => (0x01, 0x0001),
        Button::Right => (0x02, 0x0004),
        Button::Middle => (0x04, 0x0010),
        Button::Side => (0x05, 0x0040),
        Button::Extra => (0x06, 0x0040),
    };
    let data = button.data();
    let reported = if is_pressed { reported } else { reported << 1 };
    raw::report(session, Report::Mouse(MouseReport::pressed(reported, data)));
    press(&mut session.input.devices.lock().keys, key, is_pressed);
    point_at(session, button.message(is_pressed), data);
}

pub(super) fn wheel(delta: i32, is_horizontal: bool) {
    let _shared = Private::leave();
    if let Some(session) = session() {
        session.input.end_call();
        let action = Action::Wheel {
            delta,
            is_horizontal,
        };
        low_level::enter(session, action, false);
    }
}

pub(crate) fn turn_wheel(session: &Session, delta: i32, is_horizontal: bool) {
    const TURNED: u16 = 0x0400;
    const TURNED_SIDEWAYS: u16 = 0x0800;
    let (number, reported) = if is_horizontal {
        (WM_MOUSEHWHEEL, TURNED_SIDEWAYS)
    } else {
        (WM_MOUSEWHEEL, TURNED)
    };
    let report = MouseReport::pressed(reported, delta as i16 as u16);
    raw::report(session, Report::Mouse(report));
    point_at(session, number, delta as i16 as u16);
}

fn press(keys: &mut KeyStates, key: u8, is_pressed: bool) {
    let state = &mut keys[usize::from(key)];
    if is_pressed {
        if *state & HELD == 0 {
            *state ^= TOGGLED;
        }
        *state |= HELD;
    } else {
        *state &= !HELD;
    }
}

fn unsided(key: u8) -> u8 {
    match key {
        0xa0 | 0xa1 => VK_SHIFT,
        0xa2 | 0xa3 => VK_CONTROL,
        0xa4 | 0xa5 => VK_MENU,
        key => key,
    }
}

pub(crate) fn press_as(session: &Session, key: u8, scan: ScanCode, is_pressed: bool, unit: u16) {
    let (keys, was_down, has_alt) = {
        let mut devices = session.input.devices.lock();
        let was_down = devices.keys[usize::from(key)] & HELD != 0;
        press(&mut devices.keys, key, is_pressed);
        let common = unsided(key);
        if common != key {
            let left = match common {
                VK_SHIFT => 0xa0,
                VK_CONTROL => 0xa2,
                _ => 0xa4,
            };
            let is_held = (devices.keys[left] | devices.keys[left + 1]) & HELD != 0;
            press(&mut devices.keys, common, is_held);
        }
        let held = |key: u8| devices.keys[usize::from(key)] & HELD != 0;
        let has_alt = held(VK_MENU) && !held(VK_CONTROL);
        (devices.keys, was_down, has_alt)
    };
    let (focus, active) = {
        let windows = session.windows.lock();
        let attention = windows.attention_around(windows.foreground);
        (attention.focus, attention.active)
    };
    let common = unsided(key);
    let is_system = has_alt || common == VK_MENU && !is_pressed && was_down || common == VK_F10;
    let is_system = is_system || focus == 0;
    let mut bits = 1 | scan.message_bits();
    if has_alt {
        bits |= ALT_IS_DOWN;
    }
    if was_down {
        bits |= KEY_WAS_DOWN;
    }
    let number = match (is_pressed, is_system) {
        (true, false) => WM_KEYDOWN,
        (true, true) => WM_SYSKEYDOWN,
        (false, false) => WM_KEYUP,
        (false, true) => WM_SYSKEYUP,
    };
    if !is_pressed {
        bits |= KEY_IS_UP | KEY_WAS_DOWN;
    }
    if is_pressed && press_hotkey(session, common, &keys, was_down) {
        return;
    }
    if unit == 0 {
        report_key(session, common, scan, is_pressed, number);
    }
    if session
        .input
        .subscriptions
        .is_exclusive(DeviceKind::Keyboard)
    {
        return;
    }
    let window = if focus != 0 { focus } else { active };
    let input = Input::Key {
        window,
        number,
        key: common,
        bits,
        unit,
        keys: Box::new(keys),
    };
    deliver(session, window, input);
}

fn report_key(session: &Session, key: u8, scan: ScanCode, is_pressed: bool, number: u32) {
    const IS_RELEASE: u16 = 1;
    const IS_EXTENDED: u16 = 2;
    const IS_EXTENDED_FURTHER: u16 = 4;
    let mut flags = match scan.0 >> 8 {
        0xe0 => IS_EXTENDED,
        0xe1 => IS_EXTENDED_FURTHER,
        _ => 0,
    };
    if !is_pressed {
        flags |= IS_RELEASE;
    }
    let report = KeyReport::new(scan.0 & 0xff, flags, key.into(), number);
    raw::report(session, Report::Key(report));
}

fn press_hotkey(session: &Session, key: u8, keys: &KeyStates, is_repeated: bool) -> bool {
    const WM_HOTKEY: u32 = 0x0312;
    const MODIFIERS: [([u8; 2], u32); 4] = [
        ([VK_MENU, VK_MENU], 1),
        ([VK_CONTROL, VK_CONTROL], 2),
        ([VK_SHIFT, VK_SHIFT], 4),
        ([0x5b, 0x5c], 8),
    ];
    let held = MODIFIERS
        .iter()
        .filter(|(either, _)| either.iter().any(|key| keys[usize::from(*key)] & HELD != 0))
        .fold(0, |held, (_, bit)| held | bit);
    let hotkey = {
        let devices = session.input.devices.lock();
        let is_meant = |hotkey: &&Hotkey| (hotkey.modifiers, hotkey.key) == (held, key);
        devices.hotkeys.iter().find(is_meant).copied()
    };
    let Some(hotkey) = hotkey else {
        return false;
    };
    if (!is_repeated || hotkey.repeats)
        && let Some(thread) = session.threads.get(hotkey.thread)
    {
        let long = u64::from(held) | u64::from(key) << 16;
        let wide = i64::from(hotkey.identifier) as u64;
        thread
            .queue
            .post(Message::new(hotkey.window, WM_HOTKEY, wide, long));
    }
    true
}

pub(crate) fn text_action(unit: u16, is_pressed: bool) -> Action {
    Action::Key {
        key: VK_PACKET,
        scan: ScanCode(0),
        is_pressed,
        unit,
    }
}

fn key_typing(session: &Session, letter: char) -> Option<(u8, ScanCode)> {
    const SHIFTED: u8 = 1;
    let layout = session.input.layout()?;
    let states = session.input.keys();
    let is_held = |key: u8| states[usize::from(key)] & HELD != 0;
    let unit = u16::try_from(u32::from(letter)).ok()?;
    let [key, modifiers] = layout.key_for(unit)?.to_le_bytes();
    let is_shortcut = is_held(VK_CONTROL) || is_held(VK_MENU);
    let types_it = modifiers == if is_held(VK_SHIFT) { SHIFTED } else { 0 };
    let scan = layout.scan_code(key)?;
    (is_shortcut || types_it).then_some((key, scan))
}

pub(super) fn key(code: u32, is_pressed: bool) {
    let _shared = Private::leave();
    let Some(session) = session() else {
        return;
    };
    if is_pressed {
        session.input.end_call();
    }
    let foreign = {
        let _private = Private::enter();
        let mut foreign = FOREIGN.lock();
        foreign
            .as_mut()
            .map(|keymap| keymap.stroke(code, is_pressed))
    };
    let scan = match foreign {
        Some(Some(Stroke::Text(letter))) => {
            if let Some((key, scan)) = key_typing(session, letter) {
                low_level::enter(session, Action::key(key, scan, is_pressed), false);
                return;
            }
            for unit in letter.encode_utf16(&mut [0; 2]) {
                low_level::enter(session, text_action(*unit, is_pressed), false);
            }
            return;
        }
        Some(Some(Stroke::Key(scan))) => Some(scan),
        Some(None) => None,
        None => ScanCode::from_linux(code),
    };
    let (Some(scan), Some(layout)) = (scan, session.input.layout()) else {
        tracing::debug!(code, "unknown key");
        return;
    };
    let states = session.input.keys();
    let key = layout.virtual_key(scan, &states);
    if key != 0 {
        low_level::enter(session, Action::key(key, scan, is_pressed), false);
    }
}

pub(super) fn held_changed(held: u32) {
    static PRESSED: AtomicU32 = AtomicU32::new(0);
    const MODIFIERS: [(u32, u8, u8, u16); 3] = [
        (1 << 0, VK_SHIFT, 0xa0, 0x2a),
        (1 << 2, VK_CONTROL, 0xa2, 0x1d),
        (1 << 3, VK_MENU, 0xa4, 0x38),
    ];
    let _shared = Private::leave();
    let Some(session) = session() else {
        return;
    };
    for (bit, common, key, scan) in MODIFIERS {
        let is_down = session.input.keys()[usize::from(common)] & HELD != 0;
        let is_ours = PRESSED.load(Ordering::Relaxed) & bit != 0;
        if held & bit != 0 && !is_down {
            PRESSED.fetch_or(bit, Ordering::Relaxed);
            low_level::enter(session, Action::key(key, ScanCode(scan), true), false);
        } else if held & bit == 0 && is_ours {
            PRESSED.fetch_and(!bit, Ordering::Relaxed);
            low_level::enter(session, Action::key(key, ScanCode(scan), false), false);
        }
    }
}

pub(super) fn locks_changed(locked: u32) {
    let _shared = Private::leave();
    let Some(session) = session() else {
        return;
    };
    let mut devices = session.input.devices.lock();
    for (key, bit) in [(VK_CAPITAL, CAPS_LOCK_BIT), (VK_NUMLOCK, NUM_LOCK_BIT)] {
        let state = &mut devices.keys[usize::from(key)];
        *state &= !TOGGLED;
        if locked & bit != 0 {
            *state |= TOGGLED;
        }
    }
}

pub(super) fn keymap_changed(keymap: &str) {
    let _shared = Private::leave();
    let Some(session) = session() else {
        return;
    };
    let known = layout_for(keymap);
    let (name, language) = known.unwrap_or(AMERICAN);
    let language = identifier_in(language, person_language());
    let layout = Layout::load(name, language).map(Arc::new);
    {
        let _private = Private::enter();
        *FOREIGN.lock() = match known {
            Some(_) => None,
            None => ForeignKeymap::new(keymap),
        };
    }
    let mut devices = session.input.devices.lock();
    devices.layout = layout;
}

pub(super) fn focus_arrived(window: u32) {
    let _shared = Private::leave();
    if let Some(session) = session() {
        session.set_foreground(window);
        let_go_of_all(session);
        hand_over(session, window, Task::Focused(window));
    }
}

pub(super) fn focus_left(window: u32) {
    let _shared = Private::leave();
    let Some(session) = session() else {
        return;
    };
    if session.leave_foreground(window) {
        let_go_of_all(session);
    }
    hand_over(session, window, Task::Unfocused(window));
}

fn let_go_of_all(session: &Session) {
    {
        let mut devices = session.input.devices.lock();
        for state in &mut devices.keys {
            *state &= !HELD;
        }
    }
    session.input.let_go();
}
