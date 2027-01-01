use rikka_nt_kernel::subsystem::current_thread_id;

use crate::geometry::Point;
use crate::hooks::{self, Data};
use crate::input::{self, Button};
use crate::keyboard::{ScanCode, VK_CONTROL, VK_F10, VK_MENU};
use crate::messages::{
    WM_KEYDOWN, WM_KEYUP, WM_MOUSEMOVE, WM_SYSKEYDOWN, WM_SYSKEYUP, milliseconds,
};
use crate::session::Session;
use crate::tasks::Task;

const WM_MOUSEWHEEL: u32 = 0x020a;
const WM_MOUSEHWHEEL: u32 = 0x020e;

/// A change of keys or the mouse, which low-level hooks see before it happens
/// and may keep from happening.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Action {
    Key {
        key: u8,
        scan: ScanCode,
        is_pressed: bool,
        unit: u16,
    },
    Button {
        button: Button,
        is_pressed: bool,
    },
    Wheel {
        delta: i32,
        is_horizontal: bool,
    },
    Motion {
        at: Point,
    },
}

impl Action {
    pub(crate) fn key(key: u8, scan: ScanCode, is_pressed: bool) -> Self {
        Self::Key {
            key,
            scan,
            is_pressed,
            unit: 0,
        }
    }

    fn kind(self) -> i32 {
        match self {
            Self::Key { .. } => hooks::KEYBOARD_LOW_LEVEL,
            _ => hooks::MOUSE_LOW_LEVEL,
        }
    }

    fn apply(self, session: &Session) {
        match self {
            Self::Key {
                key,
                scan,
                is_pressed,
                unit,
            } => input::press_as(session, key, scan, is_pressed, unit),
            Self::Button { button, is_pressed } => {
                input::press_button(session, button, is_pressed);
            }
            Self::Wheel {
                delta,
                is_horizontal,
            } => input::turn_wheel(session, delta, is_horizontal),
            Self::Motion { .. } => {}
        }
    }

    fn told(self, session: &Session, is_injected: bool) -> (u32, Data) {
        match self {
            Self::Key {
                key,
                scan,
                is_pressed,
                unit,
            } => key_told(session, (key, scan, unit), is_pressed, is_injected),
            Self::Button { button, is_pressed } => {
                let data = u32::from(button.data()) << 16;
                let at = session.input.pointer();
                let number = button.message(is_pressed);
                mouse_told(number, at, data, is_injected)
            }
            Self::Wheel {
                delta,
                is_horizontal,
            } => {
                let number = if is_horizontal {
                    WM_MOUSEHWHEEL
                } else {
                    WM_MOUSEWHEEL
                };
                let data = u32::from(delta as i16 as u16) << 16;
                mouse_told(number, session.input.pointer(), data, is_injected)
            }
            Self::Motion { at } => mouse_told(WM_MOUSEMOVE, at, 0, is_injected),
        }
    }
}

fn key_told(
    session: &Session,
    (key, scan, unit): (u8, ScanCode, u16),
    is_pressed: bool,
    is_injected: bool,
) -> (u32, Data) {
    const EXTENDED: u32 = 0x01;
    const INJECTED: u32 = 0x10;
    const ALT_IS_DOWN: u32 = 0x20;
    const IS_UP: u32 = 0x80;
    let states = session.input.keys();
    let is_held = |key: u8| states[usize::from(key)] & rikka_nt_measures::key::HELD != 0;
    let is_alt = matches!(key, VK_MENU | 0xa4 | 0xa5);
    let has_alt = is_held(VK_MENU) || is_alt && is_pressed;
    let is_system = has_alt && !is_held(VK_CONTROL) || key == VK_F10;
    let number = match (is_pressed, is_system) {
        (true, false) => WM_KEYDOWN,
        (true, true) => WM_SYSKEYDOWN,
        (false, false) => WM_KEYUP,
        (false, true) => WM_SYSKEYUP,
    };
    let mut flags = 0;
    if scan.0 >> 8 == 0xe0 {
        flags |= EXTENDED;
    }
    if is_injected {
        flags |= INJECTED;
    }
    if has_alt {
        flags |= ALT_IS_DOWN;
    }
    if !is_pressed {
        flags |= IS_UP;
    }
    let code = if unit == 0 { scan.0 & 0xff } else { unit };
    let words = [key.into(), code.into(), flags, milliseconds(), 0, 0];
    (number, Data::LowKey(packed(&words)))
}

fn packed<const N: usize>(words: &[u32]) -> [u8; N] {
    let mut bytes = [0; N];
    for (room, word) in bytes.as_chunks_mut().0.iter_mut().zip(words) {
        *room = word.to_le_bytes();
    }
    bytes
}

fn mouse_told(number: u32, at: Point, data: u32, is_injected: bool) -> (u32, Data) {
    let words = [
        at.x as u32,
        at.y as u32,
        data,
        is_injected.into(),
        milliseconds(),
        0,
        0,
        0,
    ];
    (number, Data::LowPointing(packed(&words)))
}

pub(crate) fn enter(session: &Session, action: Action, is_injected: bool) {
    let owner = session.hooks.owner_of(action.kind());
    if is_injected && owner == Some(current_thread_id()) {
        run(session, action, is_injected);
        return;
    }
    match owner.and_then(|owner| session.threads.get(owner)) {
        Some(thread) => thread.queue.post_task(Task::Hooked(action, is_injected)),
        None => action.apply(session),
    }
}

pub(crate) fn run(session: &Session, action: Action, is_injected: bool) {
    let (number, mut data) = action.told(session, is_injected);
    let is_kept = hooks::run_low_level(session, action.kind(), number.into(), &mut data) != 0;
    if !is_kept {
        action.apply(session);
    }
}
