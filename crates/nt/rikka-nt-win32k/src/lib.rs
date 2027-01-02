//! The window manager and graphics interface of Windows: answers the system
//! calls of an unmodified `win32u.dll`.

mod accelerators;
mod activation;
mod app_frame;
mod atoms;
mod attention;
mod caret;
mod child_frame;
mod classes;
mod clipboard;
mod colors;
mod composed;
mod contacts;
mod create;
mod cursors;
mod default;
mod devices;
mod display;
mod dragging;
mod events;
mod foreign;
mod frame;
mod gdi;
mod handles;
mod heap;
mod hooks;
mod immersive;
mod input;
mod keyboard;
mod keystrokes;
mod layout;
mod looks;
mod low_level;
mod menus;
mod messages;
mod metrics;
mod mouse;
mod oem;
mod paint;
mod position;
mod procedures;
mod raw;
mod record;
mod screen;
mod scroll;
mod services;
mod session;
mod shell_hooks;
mod standing;
mod stations;
mod taskbar;
mod tasks;
mod text;
mod text_services;
mod threads;
mod windows;
mod worlds;
mod writers;
mod writing;

use std::collections::HashMap;

use rikka_nt_abi::NtStatus;
use rikka_nt_kernel::Subsystem;
use rikka_nt_kernel::subsystem::{Entry, Keeper, ObjectRef, Presence, User, is_of_person};
use rikka_nt_measures::geometry;
use rikka_nt_shared::Private;

pub use crate::dragging::{
    DragEvent, EFFECT_COPY, EFFECT_LINK, EFFECT_MOVE, FILES, Offered, Picture, Position, Taker,
    Target, answer_drag, bitmap_bytes, cancel_drag, clipboard_format, drag_events, drop_files,
    finish_drag, inside_of, receive_drags, render_drag, start_drag,
};
pub use crate::taskbar::{
    WM_HOST_APPS, WM_WATCHED_GONE, call_from_taskbar, icon_picture, open_taskbar, post_message,
    process_of_window, serve_taskbar, watch_window,
};
pub use crate::writing::{Composition, Field, arrived, attend, receive_compositions, show_caret};
pub use rikka_nt_measures::geometry::Point;

use crate::messages::post;
use crate::session::Session;

/// The kernel's part for windows and graphics.
#[derive(Debug, Default)]
pub struct WindowManager;

impl Subsystem for WindowManager {
    fn library(&self) -> &'static str {
        "win32u.dll"
    }

    fn services(&self) -> HashMap<&'static str, Entry> {
        rikka_nt_graphics::set_screen(screen::WindowScreen);
        if let Err(status) = Session::prepare() {
            tracing::error!(%status, "failed to make window manager");
        }
        let mut all = services::services();
        all.extend(rikka_nt_graphics::services());
        all
    }

    fn ports(&self) -> &'static [(&'static str, Keeper)] {
        &[composed::PORT]
    }

    fn connect(&self, data: User<u8>, len: u32) -> Result<(), NtStatus> {
        Session::current()?.connect(data, len)
    }

    fn attach_thread(&self) -> Result<(), NtStatus> {
        let session = Session::current()?;
        session.enter()?;
        if is_of_person() && !session.display.is_headless() {
            session.taskbar.ensure();
        }
        threads::attach(session)
    }

    fn devices_changed(&self) {
        if let Ok(session) = Session::current() {
            devices::tree_changed(session);
        }
    }

    fn volume_changed(&self, letter: char, presence: Presence) {
        if let Ok(session) = Session::current() {
            devices::volume_changed(session, letter, presence);
        }
    }

    fn keep_awake(&self, is_wanted: bool) {
        if let Ok(session) = Session::current() {
            session.display.keep_awake(is_wanted);
        }
    }

    fn gamepad_reported(&self, number: u32, report: &[u8]) {
        if let Ok(session) = Session::current() {
            raw::report_gamepad(session, number, report);
        }
    }

    fn look(&self) -> Vec<u32> {
        let dots = Session::current().map(|session| session.dots().0);
        dots.into_iter().map(u32::from).collect()
    }

    fn shared_bitmaps(&self, sections: &mut Vec<ObjectRef>) -> Vec<u8> {
        let session = Session::current();
        session.map_or_else(
            |_| Vec::new(),
            |session| gdi::themes::save(&session.gdi, sections),
        )
    }

    fn restore_shared_bitmaps(&self, sections: &[ObjectRef], saved: &[u8]) -> bool {
        Session::current().is_ok_and(|session| gdi::themes::restore(&session.gdi, sections, saved))
    }

    fn shell(&self) -> Result<u32, NtStatus> {
        let _shared = Private::leave();
        let session = Session::current()?;
        let taskbar = session.taskbar.ensure();
        let windows = session.windows.lock();
        let taskbar = windows.get(taskbar).ok_or(NtStatus::NOT_FOUND)?;
        Ok(taskbar.process)
    }

    fn hide_shell(&self) {
        let _shared = Private::leave();
        if let Ok(session) = Session::current() {
            session.taskbar.hide_shell(session);
        }
    }

    fn reveal_shell(&self) {
        let _shared = Private::leave();
        if let Ok(session) = Session::current() {
            session.taskbar.reveal_shell(session);
        }
    }

    fn host_apps(&self) {
        let _shared = Private::leave();
        if let Ok(session) = Session::current() {
            post(session, session.taskbar.ensure(), WM_HOST_APPS, 0, 0);
        }
    }

    fn process_exited(&self, process: u32) {
        if let Ok(session) = Session::current() {
            session.forget_process(process);
        }
    }

    fn thread_exited(&self, thread: u32) {
        if let Ok(session) = Session::current() {
            session.forget_thread(thread);
        }
    }
}
