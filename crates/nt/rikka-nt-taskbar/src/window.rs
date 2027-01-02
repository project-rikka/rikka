use std::sync::OnceLock;

use rikka_nt_abi::NtStatus;
use rikka_nt_kernel::function_table;
use rikka_nt_kernel::subsystem::{
    AppShell, Protect, User, allocate, call_function, driver_functions, windows_functions,
};
use rikka_nt_shared::Mutex;
use rikka_nt_win32k::{WM_HOST_APPS, WM_WATCHED_GONE, open_taskbar};

use crate::icons::Icons;
use crate::order::Order;

const WM_COPYDATA: u32 = 0x004a;
const WM_CLOSE: u32 = 0x0010;
const WM_DISPLAYCHANGE: u32 = 0x007e;
const ORDER_FOR_ICON: u64 = 1;

const STYLE_POPUP: u64 = 0x8000_0000;
const STYLE_CHILD: u64 = 0x4000_0000;
const STYLE_CLIP_SIBLINGS: u64 = 0x0400_0000;
const STYLE_CLIP_CHILDREN: u64 = 0x0200_0000;
const TOOL_WINDOW: u64 = 0x80;
const DESKTOP_STYLE: u64 = STYLE_POPUP | STYLE_CLIP_SIBLINGS | STYLE_CLIP_CHILDREN;

static ICONS: Mutex<Option<Icons>> = Mutex::new(None);
static DEFAULT_PROCEDURE: OnceLock<u64> = OnceLock::new();
static COVER: OnceLock<Cover> = OnceLock::new();
static TASK_MANAGER: OnceLock<u64> = OnceLock::new();
static APPS: OnceLock<AppShell> = OnceLock::new();

/// Runs as the shell in a process of its own, until the session ends: the
/// desktop every program can find, the taskbar and, once asked for, what shows
/// apps.
#[must_use]
pub fn serve() -> u32 {
    match run() {
        Ok(()) => 0,
        Err(status) => {
            tracing::error!(%status, "taskbar failed");
            status.0
        }
    }
}

#[derive(Debug)]
struct Desk {
    next: u64,
}

impl Desk {
    fn put(&mut self, bytes: &[u8]) -> Result<u64, NtStatus> {
        let at = self.next;
        User::new(at).write_all(bytes)?;
        self.next = (at + bytes.len() as u64).next_multiple_of(16);
        Ok(at)
    }

    fn text(&mut self, text: &str) -> Result<u64, NtStatus> {
        let units = text.encode_utf16().chain([0]);
        self.put(&units.flat_map(u16::to_le_bytes).collect::<Vec<_>>())
    }

    fn window(&mut self, maker: Maker, wanted: Wanted) -> Result<u64, NtStatus> {
        const CLASS_LEN: u32 = 80;
        const CLASS_WORDS: usize = 9;
        let class_name = self.text(wanted.class)?;
        let title = match wanted.title {
            Some(title) => self.text(title)?,
            None => 0,
        };
        let mut words = [0u64; CLASS_WORDS + 1];
        words[0] = CLASS_LEN.into();
        words[1] = wanted.procedure;
        words[8] = class_name;
        let class = self.put(&words.map(u64::to_le_bytes).concat())?;
        call_function(maker.register, &[class])?;
        let [style, extended_style] = [wanted.style, wanted.extended_style];
        let parent = wanted.parent;
        let arguments = [
            extended_style,
            class_name,
            title,
            style,
            0,
            0,
            0,
            0,
            parent,
            0,
            0,
            0,
        ];
        match call_function(maker.create, &arguments)? {
            0 => Err(NtStatus::UNSUCCESSFUL),
            window => Ok(window),
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Maker {
    register: u64,
    create: u64,
}

#[derive(Clone, Copy, Debug)]
struct Wanted {
    class: &'static str,
    title: Option<&'static str>,
    procedure: u64,
    style: u64,
    extended_style: u64,
    parent: u64,
}

#[derive(Clone, Copy, Debug)]
struct Cover {
    metric: u64,
    place: u64,
}

impl Cover {
    fn screen(self, window: u64) -> Result<(), NtStatus> {
        const VIRTUAL_SCREEN: [u64; 4] = [76, 77, 78, 79];
        const BOTTOM: u64 = 1;
        const NO_ACTIVATE_AND_SHOW: u64 = 0x0010 | 0x0040;
        let mut sides = [0; VIRTUAL_SCREEN.len()];
        for (side, metric) in sides.iter_mut().zip(VIRTUAL_SCREEN) {
            *side = call_function(self.metric, &[metric])?;
        }
        let [x, y, width, height] = sides;
        let arguments = [window, BOTTOM, x, y, width, height, NO_ACTIVATE_AND_SHOW];
        call_function(self.place, &arguments)?;
        Ok(())
    }
}

fn run() -> Result<(), NtStatus> {
    const DESK_LEN: usize = 0x1000;
    const MESSAGE_LEN: usize = 48;
    let names = [
        "RegisterClassExW",
        "CreateWindowExW",
        "DefWindowProcW",
        "GetMessageW",
        "TranslateMessage",
        "DispatchMessageW",
        "GetSystemMetrics",
        "SetWindowPos",
        "SetShellWindow",
        "SetProgmanWindow",
    ];
    let [
        register,
        create,
        default,
        get,
        translate,
        dispatch,
        metric,
        place,
        set_shell,
        set_program_manager,
    ] = windows_functions("user32.dll", names)?;
    let _ = DEFAULT_PROCEDURE.set(default);
    let procedures = driver_functions(function_table! {
        TaskbarWindow => heard,
        DesktopWindow => heard_by_desktop,
        TaskManagerWindow => heard_by_task_manager,
    })?;
    let mut desk = Desk {
        next: allocate(DESK_LEN, Protect::READ_WRITE)?.start as u64,
    };
    let maker = Maker { register, create };
    let cover = *COVER.get_or_init(|| Cover { metric, place });
    let desktop = desk.window(
        maker,
        Wanted {
            class: "Progman",
            title: Some("Program Manager"),
            procedure: procedures[1],
            style: DESKTOP_STYLE,
            extended_style: TOOL_WINDOW,
            parent: 0,
        },
    )?;
    call_function(set_shell, &[desktop])?;
    call_function(set_program_manager, &[desktop])?;
    cover.screen(desktop)?;
    let task_manager = desk.window(
        maker,
        Wanted {
            class: "TaskSwitcherWnd",
            title: Some("Task Switching"),
            procedure: procedures[2],
            style: STYLE_POPUP,
            extended_style: TOOL_WINDOW,
            parent: 0,
        },
    )?;
    let _ = TASK_MANAGER.set(task_manager);
    *ICONS.lock() = Some(Icons::new());
    let taskbar = desk.window(
        maker,
        Wanted {
            class: "Shell_TrayWnd",
            title: None,
            procedure: procedures[0],
            style: STYLE_POPUP,
            extended_style: TOOL_WINDOW,
            parent: 0,
        },
    )?;
    desk.window(
        maker,
        Wanted {
            class: "TrayNotifyWnd",
            title: None,
            procedure: procedures[0],
            style: STYLE_CHILD,
            extended_style: 0,
            parent: taskbar,
        },
    )?;
    open_taskbar(taskbar as u32);
    let message = desk.put(&[0; MESSAGE_LEN])?;
    while call_function(get, &[message, 0, 0, 0])? as i32 > 0 {
        call_function(translate, &[message])?;
        call_function(dispatch, &[message])?;
    }
    Ok(())
}

fn heard(window: u64, number: u32, wide: u64, long: u64) -> u64 {
    match number {
        WM_COPYDATA => obey(long).unwrap_or_default().into(),
        WM_WATCHED_GONE => {
            if let Some(icons) = &mut *ICONS.lock() {
                icons.window_gone(wide as u32);
            }
            0
        }
        WM_HOST_APPS => {
            host_apps();
            0
        }
        _ => by_default(window, number, wide, long),
    }
}

fn host_apps() {
    let Some(task_manager) = TASK_MANAGER.get().filter(|_| APPS.get().is_none()) else {
        return;
    };
    match AppShell::start(*task_manager) {
        Ok(apps) => {
            let _ = APPS.set(apps);
            tracing::debug!("shell shows apps");
        }
        Err(status) => tracing::error!(%status, "failed to start shell of apps"),
    }
}

fn heard_by_task_manager(window: u64, number: u32, wide: u64, long: u64) -> u64 {
    if APPS.get().is_some_and(|apps| apps.hear(number, wide, long)) {
        return 0;
    }
    by_default(window, number, wide, long)
}

fn heard_by_desktop(window: u64, number: u32, wide: u64, long: u64) -> u64 {
    match number {
        WM_CLOSE => 0,
        WM_DISPLAYCHANGE => {
            if let Some(Err(status)) = COVER.get().map(|cover| cover.screen(window)) {
                tracing::warn!(%status, "failed to cover screen with desktop");
            }
            0
        }
        _ => by_default(window, number, wide, long),
    }
}

fn by_default(window: u64, number: u32, wide: u64, long: u64) -> u64 {
    let Some(default) = DEFAULT_PROCEDURE.get() else {
        return 0;
    };
    let arguments = [window, number.into(), wide, long];
    call_function(*default, &arguments).unwrap_or_default()
}

fn obey(data: u64) -> Result<bool, NtStatus> {
    const MOST: u64 = 0x1_0000;
    let [kind, len, at] = User::<[u64; 3]>::new(data).read()?;
    if kind != ORDER_FOR_ICON {
        return Ok(false);
    }
    let bytes = User::<u8>::new(at).read_all(u64::from(len as u32).min(MOST) as usize)?;
    let Some(order) = Order::read(&bytes) else {
        return Ok(false);
    };
    tracing::debug!(?order, "icon");
    let mut icons = ICONS.lock();
    Ok(icons.as_mut().is_some_and(|icons| icons.obey(&order)))
}
