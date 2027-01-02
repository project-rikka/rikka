use crate::events::{self, event, object};
use crate::hooks;
use crate::layout::server_info;
use crate::messages::{
    Manner, Message, WM_ACTIVATE, WM_ACTIVATEAPP, WM_KILLFOCUS, WM_NCACTIVATE, WM_SETFOCUS,
    call_window, send, send_from_program,
};
use crate::position;
use crate::session::Session;
use crate::text_services;
use crate::windows::{Place, STYLE_CHILD, STYLE_DISABLED, STYLE_MINIMIZED};

const INACTIVE: u64 = 0;
const ACTIVE: u64 = 1;
const CLICK_ACTIVE: u64 = 2;

fn send_if(session: &Session, window: u32, number: u32, wide: u64, long: u64) -> u64 {
    if window == 0 {
        return 0;
    }
    send(session, window, number, wide, long)
}

fn raise(session: &Session, window: u32) {
    let overtaken = {
        let mut windows = session.windows.lock();
        windows.restack(&session.desktop, window, Place::Top)
    };
    position::show_overtaking(session, &overtaken);
}

pub(crate) fn take_foreground(session: &Session, window: u32) {
    let active = session.windows.lock().attention().active;
    if active == window {
        raise(session, window);
    } else {
        activate(session, window, false);
    }
}

pub(crate) fn activate(session: &Session, window: u32, is_click: bool) {
    let (before, [from, to]) = {
        let windows = session.windows.lock();
        let Some(wanted) = windows.get(window) else {
            return;
        };
        if wanted.style & (STYLE_CHILD | STYLE_DISABLED) != 0 {
            return;
        }
        let before = windows.attention().active;
        let from = windows.get(before).map_or(0, |before| before.thread);
        (before, [from, wanted.thread])
    };
    if before == window || !hooks::allows_activation(session, window, is_click, before) {
        return;
    }
    tracing::debug!(window, before, is_click, "window becomes active");
    if before != 0 && send_if(session, before, WM_NCACTIVATE, 0, window.into()) == 0 {
        return;
    }
    send_if(session, before, WM_ACTIVATE, INACTIVE, window.into());
    {
        let mut windows = session.windows.lock();
        if windows.get(window).is_none() {
            return;
        }
        windows.change_attention(|attention| attention.active = window);
    }
    raise(session, window);
    if from != to {
        tell_windows_of(session, from, false, to);
        tell_windows_of(session, to, true, from);
    }
    send(session, window, WM_NCACTIVATE, 1, before.into());
    let how = if is_click { CLICK_ACTIVE } else { ACTIVE };
    let is_minimized = session
        .windows
        .lock()
        .get(window)
        .is_some_and(|window| window.style & STYLE_MINIMIZED != 0);
    let wide = how | u64::from(is_minimized) << 16;
    send(session, window, WM_ACTIVATE, wide, before.into());
    let (active, focus) = {
        let windows = session.windows.lock();
        (windows.attention().active, windows.attention().focus)
    };
    let has_focus = session.windows.lock().is_within(focus, window);
    if active == window && !has_focus {
        set_focus(session, window);
    }
}

pub(crate) fn deactivate(session: &Session, window: u32) {
    let (active, thread) = {
        let windows = session.windows.lock();
        let active = windows.attention().active;
        let Some(known) = windows.get(active).filter(|_| active == window) else {
            return;
        };
        (active, known.thread)
    };
    tracing::debug!(window, "window is active no more");
    send(session, active, WM_NCACTIVATE, 0, 0);
    send(session, active, WM_ACTIVATE, INACTIVE, 0);
    session
        .windows
        .lock()
        .change_attention(|attention| attention.active = 0);
    tell_windows_of(session, thread, false, 0);
    set_focus(session, 0);
}

fn tell_windows_of(session: &Session, thread: u32, is_active: bool, other: u32) {
    if thread == 0 {
        return;
    }
    let tops: Vec<u32> = {
        let windows = session.windows.lock();
        let is_own = |window: &&u32| {
            windows
                .get(**window)
                .is_some_and(|window| window.thread == thread)
        };
        windows
            .top_levels()
            .iter()
            .filter(is_own)
            .copied()
            .collect()
    };
    for top in tops {
        let told = Message::new(top, WM_ACTIVATEAPP, is_active.into(), other.into());
        send_from_program(session, top, &told, false, Manner::Notify);
    }
}

pub(crate) fn set_focus(session: &Session, window: u32) -> u32 {
    let before = {
        let mut windows = session.windows.lock();
        windows.change_attention(|attention| std::mem::replace(&mut attention.focus, window))
    };
    if before == window {
        return before;
    }
    tracing::debug!(window, before, "focus moves");
    if before != 0 {
        let about = if window == 0 { before } else { window };
        text_services::tell_of_focus(session, about, false);
    }
    send_if(session, before, WM_KILLFOCUS, window.into(), 0);
    session.writers.focus(session, before, false);
    let has_focus = || window != 0 && session.windows.lock().attention().focus == window;
    if has_focus() {
        session.writers.focus(session, window, true);
        events::raise(session, event::FOCUSED, window, object::CLIENT);
        send(session, window, WM_SETFOCUS, before.into(), 0);
    }
    if has_focus() {
        text_services::tell_of_focus(session, window, true);
    }
    before
}

pub(crate) fn focus(session: &Session, window: u32) -> u32 {
    if window != 0 {
        let top = {
            let windows = session.windows.lock();
            let mut at = window;
            while let Some(above) = windows.get(at) {
                if above.style & (STYLE_DISABLED | STYLE_MINIMIZED) != 0 {
                    return 0;
                }
                if above.style & STYLE_CHILD == 0 {
                    break;
                }
                at = above.parent;
            }
            at
        };
        let before = session.windows.lock().attention().focus;
        if session.windows.lock().attention().active != top {
            activate(session, top, false);
        }
        set_focus(session, window);
        return before;
    }
    set_focus(session, 0)
}

pub(crate) fn set_capture(session: &Session, window: u32) -> u32 {
    const WM_CAPTURECHANGED: u32 = 0x0215;
    let before = {
        let mut windows = session.windows.lock();
        let before =
            windows.change_attention(|attention| std::mem::replace(&mut attention.capture, window));
        let has_any = windows
            .attentions
            .iter()
            .any(|attention| attention.capture != 0);
        session
            .shared
            .put(server_info::HAS_CAPTURE, u32::from(has_any));
        before
    };
    if before != 0 && before != window {
        call_window(session, before, WM_CAPTURECHANGED, 0, window.into());
    }
    if before != window {
        if before != 0 {
            events::raise(session, event::CAPTURE_ENDED, before, object::WINDOW);
        }
        if window != 0 {
            events::raise(session, event::CAPTURE_BEGAN, window, object::WINDOW);
        }
    }
    before
}
