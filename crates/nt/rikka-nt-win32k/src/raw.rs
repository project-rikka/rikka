use std::collections::{HashMap, VecDeque};

use rikka_nt_abi::Plain;
use rikka_nt_kernel::subsystem::{gamepads, process_id};
use rikka_nt_shared::Mutex;

use crate::messages::{Input, post};
use crate::session::Session;

const INPUT_DEVICE_CHANGED: u32 = 0xfe;

pub(crate) const MOUSE_HANDLE: u64 = 0x1_0041;
pub(crate) const KEYBOARD_HANDLE: u64 = 0x1_0043;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub(crate) enum DeviceKind {
    Mouse = 0,
    Keyboard = 1,
    Other = 2,
}

impl DeviceKind {
    const GENERIC_DESKTOP: u16 = 1;
    const MOUSE: u16 = 2;
    const KEYBOARD: u16 = 6;

    fn of_usage(page: u16, usage: u16) -> Option<Self> {
        match (page, usage) {
            (Self::GENERIC_DESKTOP, Self::MOUSE) => Some(Self::Mouse),
            (Self::GENERIC_DESKTOP, Self::KEYBOARD) => Some(Self::Keyboard),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub(crate) struct Subscription {
    pub(crate) page: u16,
    pub(crate) usage: u16,
    pub(crate) flags: u32,
    pub(crate) window: u64,
}

unsafe impl Plain for Subscription {}

impl Subscription {
    const REMOVES: u32 = 0x0000_0001;
    const TAKES_PAGE: u32 = 0x0000_0020;
    const NO_LEGACY: u32 = 0x0000_0030;
    const HEARS_ALWAYS: u32 = 0x0000_0100;
    const HEARS_OF_DEVICES: u32 = 0x0000_2000;

    pub(crate) fn is_removal(&self) -> bool {
        self.flags & Self::REMOVES != 0
    }

    fn has(&self, flag: u32) -> bool {
        self.flags & flag != 0
    }

    fn is_for_gamepads(&self) -> bool {
        const DESKTOP: u16 = 1;
        const JOYSTICK: u16 = 4;
        const GAMEPAD: u16 = 5;
        self.page == DESKTOP
            && (matches!(self.usage, JOYSTICK | GAMEPAD)
                || self.usage == 0 && self.has(Self::TAKES_PAGE))
    }

    fn is_exclusive(&self) -> bool {
        self.flags & Self::NO_LEGACY == Self::NO_LEGACY
    }
}

pub(crate) fn gamepad_handle(number: u32) -> u64 {
    const FIRST: u64 = 0x2_0045;
    FIRST + (u64::from(number) << 16)
}

#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub(crate) struct MouseReport {
    pub(crate) flags: u16,
    _padding: u16,
    pub(crate) button_flags: u16,
    pub(crate) button_data: u16,
    pub(crate) raw_buttons: u32,
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) extra: u32,
}

#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub(crate) struct KeyReport {
    pub(crate) scan: u16,
    pub(crate) flags: u16,
    _reserved: u16,
    pub(crate) key: u16,
    pub(crate) message: u32,
    pub(crate) extra: u32,
}

unsafe impl Plain for MouseReport {}
unsafe impl Plain for KeyReport {}

impl MouseReport {
    pub(crate) fn moved(x: i32, y: i32) -> Self {
        Self {
            x,
            y,
            ..Self::default()
        }
    }

    pub(crate) fn pressed(flags: u16, data: u16) -> Self {
        Self {
            button_flags: flags,
            button_data: data,
            ..Self::default()
        }
    }
}

impl KeyReport {
    pub(crate) fn new(scan: u16, flags: u16, key: u16, message: u32) -> Self {
        Self {
            scan,
            flags,
            key,
            message,
            ..Self::default()
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct OtherReport {
    device: u64,
    bytes: Vec<u8>,
}

#[derive(Clone, Debug)]
pub(crate) enum Report {
    Mouse(MouseReport),
    Key(KeyReport),
    Other(OtherReport),
}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub(crate) struct Header {
    kind: u32,
    len: u32,
    device: u64,
    wide: u64,
}

unsafe impl Plain for Header {}

impl Report {
    pub(crate) fn kind(&self) -> DeviceKind {
        match self {
            Self::Mouse(_) => DeviceKind::Mouse,
            Self::Key(_) => DeviceKind::Keyboard,
            Self::Other(_) => DeviceKind::Other,
        }
    }

    pub(crate) fn header(&self) -> Header {
        const COUNTS_LEN: usize = 8;
        let (device, len) = match self {
            Self::Mouse(_) => (MOUSE_HANDLE, size_of::<MouseReport>()),
            Self::Key(_) => (KEYBOARD_HANDLE, size_of::<KeyReport>()),
            Self::Other(report) => (report.device, COUNTS_LEN + report.bytes.len()),
        };
        Header {
            kind: self.kind() as u32,
            len: (size_of::<Header>() + len) as u32,
            device,
            wide: 0,
        }
    }

    pub(crate) fn bytes(&self) -> Vec<u8> {
        let mut bytes = crate::messages::bytes_of(&self.header());
        bytes.extend(match self {
            Self::Mouse(report) => crate::messages::bytes_of(report),
            Self::Key(report) => crate::messages::bytes_of(report),
            Self::Other(report) => {
                const ONE: u32 = 1;
                let mut bytes = (report.bytes.len() as u32).to_le_bytes().to_vec();
                bytes.extend(ONE.to_le_bytes());
                bytes.extend(&report.bytes);
                bytes
            }
        });
        bytes
    }
}

#[derive(Debug, Default)]
pub(crate) struct Reports {
    last: u64,
    kept: VecDeque<(u64, Report)>,
}

impl Reports {
    pub(crate) fn keep(&mut self, report: Report) -> u64 {
        const MOST: usize = 64;
        const STEP: u64 = 2;
        self.last += STEP;
        let handle = self.last | 1;
        if self.kept.len() >= MOST {
            self.kept.pop_front();
        }
        self.kept.push_back((handle, report));
        handle
    }

    pub(crate) fn get(&self, handle: u64) -> Option<Report> {
        let found = self.kept.iter().rev().find(|(known, _)| *known == handle);
        found.map(|(_, report)| report.clone())
    }
}

#[derive(Debug, Default)]
pub(crate) struct Subscriptions(Mutex<HashMap<u32, Vec<Subscription>>>);

impl Subscriptions {
    pub(crate) fn change(&self, subscription: Subscription) {
        let mut all = self.0.lock();
        let own = all.entry(process_id()).or_default();
        own.retain(|known| (known.page, known.usage) != (subscription.page, subscription.usage));
        if !subscription.is_removal() {
            own.push(subscription);
        }
    }

    pub(crate) fn own(&self) -> Vec<Subscription> {
        self.0
            .lock()
            .get(&process_id())
            .cloned()
            .unwrap_or_default()
    }

    pub(crate) fn forget_process(&self, process: u32) {
        self.0.lock().remove(&process);
    }

    fn for_gamepads(&self) -> Vec<(u32, Subscription)> {
        let all = self.0.lock();
        all.iter()
            .flat_map(|(process, own)| own.iter().map(move |one| (*process, *one)))
            .filter(|(_, subscription)| subscription.is_for_gamepads())
            .collect()
    }

    fn for_device(&self, kind: DeviceKind) -> Option<Subscription> {
        let all = self.0.lock();
        let own = all.get(&process_id())?;
        let is_for =
            |known: &&Subscription| DeviceKind::of_usage(known.page, known.usage) == Some(kind);
        own.iter().find(is_for).copied()
    }

    pub(crate) fn is_exclusive(&self, kind: DeviceKind) -> bool {
        self.for_device(kind)
            .is_some_and(|subscription| subscription.is_exclusive())
    }
}

pub(crate) fn report_gamepad(session: &Session, number: u32, report: &[u8]) {
    let listeners = session.input.subscriptions.for_gamepads();
    if listeners.is_empty() {
        return;
    }
    let (focus, foreground) = {
        let windows = session.windows.lock();
        let focus = windows.attention_around(windows.foreground).key_window();
        (focus, windows.get(focus).map(|window| window.process))
    };
    for (process, subscription) in listeners {
        let is_active = foreground == Some(process);
        let window = match subscription.window as u32 {
            0 if is_active => focus,
            window if is_active || subscription.has(Subscription::HEARS_ALWAYS) => window,
            _ => continue,
        };
        let report = Report::Other(OtherReport {
            device: gamepad_handle(number),
            bytes: report.to_vec(),
        });
        crate::input::deliver(session, window, Input::Raw { window, report });
    }
}

#[derive(Debug, Default)]
pub(crate) struct KnownGamepads(Mutex<Vec<u32>>);

impl KnownGamepads {
    pub(crate) fn update(&self, session: &Session) {
        const ARRIVED: u64 = 1;
        const LEFT: u64 = 2;
        let now: Vec<u32> = gamepads().iter().map(|gamepad| gamepad.number).collect();
        let before = std::mem::replace(&mut *self.0.lock(), now.clone());
        let only_in = |these: &[u32], those: &[u32]| {
            let these = these.iter().filter(|number| !those.contains(number));
            these.copied().collect::<Vec<_>>()
        };
        let arrived = only_in(&now, &before).into_iter().map(|one| (one, ARRIVED));
        let left = only_in(&before, &now).into_iter().map(|one| (one, LEFT));
        let changes: Vec<_> = arrived.chain(left).collect();
        for (_, subscription) in session.input.subscriptions.for_gamepads() {
            if !subscription.has(Subscription::HEARS_OF_DEVICES) {
                continue;
            }
            for &(number, what) in &changes {
                let device = gamepad_handle(number);
                let window = subscription.window as u32;
                post(session, window, INPUT_DEVICE_CHANGED, what, device);
            }
        }
    }
}

pub(crate) fn report(session: &Session, report: Report) {
    let Some(subscription) = session.input.subscriptions.for_device(report.kind()) else {
        return;
    };
    let window = match subscription.window as u32 {
        0 => {
            let windows = session.windows.lock();
            windows.attention_around(windows.foreground).key_window()
        }
        window => window,
    };
    crate::input::deliver(session, window, Input::Raw { window, report });
}
