use std::collections::HashSet;
use std::sync::OnceLock;
use std::time::Duration;

use rikka_nt_kernel::subsystem::{current_thread_id, run_as_shell};
use rikka_nt_shared::{Condvar, Mutex, Private};

use crate::cursors::Look;
use crate::dragging::Picture;
use crate::geometry::Point;
use crate::messages::post;
use crate::session::Session;
use crate::windows::ShellRole;

const LIMIT: Duration = Duration::from_secs(5);

/// The message that tells the taskbar that a window it watches is gone.
pub const WM_WATCHED_GONE: u32 = 0x0400 + 0x100;

/// The message that asks the taskbar's thread to show apps as well.
pub const WM_HOST_APPS: u32 = 0x0400 + 0x101;

static ROUTINE: OnceLock<fn() -> u32> = OnceLock::new();

/// Has `routine` run as the shell with its desktop and taskbar, in a process of
/// its own, before the first program of the person uses a window.
pub fn serve_taskbar(routine: fn() -> u32) {
    let _ = ROUTINE.set(routine);
}

#[derive(Debug, Default)]
struct State {
    is_asked: bool,
    window: u32,
    watched: HashSet<u32>,
    hidden_desktop: u32,
}

#[derive(Default)]
pub(crate) struct Taskbar {
    state: Mutex<State>,
    opened: Condvar,
}

impl std::fmt::Debug for Taskbar {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Taskbar")
            .field("state", &self.state)
            .finish_non_exhaustive()
    }
}

impl Taskbar {
    pub(crate) fn ensure(&self) -> u32 {
        let Some(routine) = ROUTINE.get() else {
            return 0;
        };
        let mut state = self.state.lock();
        if state.window != 0 {
            return state.window;
        }
        if !state.is_asked {
            state.is_asked = true;
            drop(state);
            if let Err(status) = run_as_shell(*routine) {
                tracing::error!(%status, "failed to start shell");
                return 0;
            }
            state = self.state.lock();
        }
        let is_closed = |state: &mut State| state.window == 0;
        let (state, waited) = self.opened.wait_timeout_while(state, LIMIT, is_closed);
        if waited.timed_out() {
            tracing::error!("shell takes too long");
        }
        state.window
    }

    pub(crate) fn hide_shell(&self, session: &Session) {
        self.ensure();
        let desktop = session.windows.lock().shell_window();
        if desktop != 0 && assign_shell(session, 0) {
            self.state.lock().hidden_desktop = desktop;
        }
    }

    pub(crate) fn reveal_shell(&self, session: &Session) {
        let desktop = std::mem::take(&mut self.state.lock().hidden_desktop);
        let is_there = session.windows.lock().get(desktop).is_some();
        if is_there {
            assign_shell(session, desktop);
        }
    }

    pub(crate) fn window_gone(&self, session: &Session, window: u32) {
        let taskbar = {
            let mut state = self.state.lock();
            if state.window == window {
                *state = State::default();
                return;
            }
            if !state.watched.remove(&window) {
                return;
            }
            state.window
        };
        post(session, taskbar, WM_WATCHED_GONE, window.into(), 0);
    }
}

fn assign_shell(session: &Session, desktop: u32) -> bool {
    let (shared, windows) = (&session.shared, &session.desktop);
    let mut all = session.windows.lock();
    all.assign_shell_role(shared, windows, ShellRole::Shell, desktop)
}

/// Lets programs find the taskbar, whose window this is.
pub fn open_taskbar(window: u32) {
    let _shared = Private::leave();
    if let Ok(session) = Session::current() {
        session.taskbar.state.lock().window = window;
        session.taskbar.opened.notify_all();
        tracing::debug!(thread = current_thread_id(), window, "taskbar is there");
    }
}

/// Has the taskbar told when a window goes.
pub fn watch_window(window: u32) {
    let _shared = Private::leave();
    if let Ok(session) = Session::current() {
        session.taskbar.state.lock().watched.insert(window);
    }
}

/// The picture of an icon of any program, with premultiplied pixels.
#[must_use]
pub fn icon_picture(icon: u32) -> Option<Picture> {
    let session = Session::current().ok()?;
    let icon = session.cursors.get(icon)?;
    Some(Picture {
        width: icon.width,
        height: icon.height,
        grip: icon.hotspot,
        pixels: Look::of(session, &icon)?.into_pixels(),
    })
}

/// Posts a message to a window of any program, from any thread.
pub fn post_message(window: u32, number: u32, wide: u64, long: u64) {
    let _shared = Private::leave();
    if let Ok(session) = Session::current() {
        post(session, window, number, wide, long);
    }
}

/// Puts the pointer where the desktop says its taskbar was pressed, for the
/// program of `window` to find it there, and returns the pixel as that program
/// counts them. What the program opens at it stands there on the desktop.
pub fn call_from_taskbar(window: u32, (x, y): (i32, i32)) -> Point {
    let _shared = Private::leave();
    let Ok(session) = Session::current() else {
        return Point::default();
    };
    let world = {
        let windows = session.windows.lock();
        windows.get(window).map(|window| window.world)
    };
    let grain = session.display.fineness().grain(world.unwrap_or_default());
    let pixel = |side: i32| (f64::from(side) / grain).round() as i32;
    let at = Point {
        x: pixel(x),
        y: pixel(y),
    };
    session.input.call_from_taskbar(at);
    at
}

/// The process a window belongs to, as Linux numbers it.
#[must_use]
pub fn process_of_window(window: u32) -> Option<u32> {
    const NUMBERS_EACH: u32 = 8;
    let session = Session::current().ok()?;
    let windows = session.windows.lock();
    Some(windows.get(window)?.process / NUMBERS_EACH)
}
