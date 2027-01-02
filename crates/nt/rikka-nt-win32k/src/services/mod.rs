mod activations;
mod app_frames;
mod captions;
mod classes;
mod clipboard;
mod contacts;
mod display_changes;
mod displays;
mod exchanges;
mod injection;
mod input;
mod layered;
mod menu_marks;
mod menus;
mod messages;
mod moves;
mod painting;
mod parameters;
mod physical_monitors;
mod pointer;
mod preferences;
mod programs;
mod raw;
mod refusals;
mod relations;
mod scroll_bars;
mod shell;
mod stations;
mod system;
mod table;
mod windows;
mod writers;

use rikka_nt_kernel::subsystem::set_last_error;

use crate::session::Session;

pub(crate) use parameters::Parameters;
pub(crate) use table::services;

const ERROR_INVALID_WINDOW_HANDLE: u32 = 1400;

fn session() -> Option<&'static Session> {
    Session::current().ok()
}

fn window(session: &Session, handle: u64) -> Option<u32> {
    let found = session.windows.lock().resolve(handle as u32);
    if found.is_none() {
        set_last_error(ERROR_INVALID_WINDOW_HANDLE);
    }
    found
}
