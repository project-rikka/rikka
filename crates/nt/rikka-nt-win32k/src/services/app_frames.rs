use rikka_nt_kernel::subsystem::{current_thread_id, set_last_error};

use super::refusals::fails;
use super::windows::{set_extended_style, set_foreground, set_parent};
use super::{session, window};
use crate::app_frame::{self, Refusal};
use crate::position::{self, SHOW_HIDE, SHOW_UNACTIVATED};
use crate::session::Session;
use crate::windows::EXTENDED_LAYERED;

const ERROR_ACCESS_DENIED: u32 = 5;
const ERROR_INVALID_PARAMETER: u32 = 87;
const ERROR_INVALID_WINDOW_HANDLE: u32 = 1400;

pub(super) fn guest(frame: u64) -> u64 {
    let Some(session) = session() else {
        return 0;
    };
    let Some(frame) = window(session, frame) else {
        return 0;
    };
    let is_frame = {
        let windows = session.windows.lock();
        let window = windows.get(frame);
        window.is_some_and(|window| window.app_frame.is_some())
    };
    if !is_frame {
        set_last_error(ERROR_INVALID_PARAMETER);
    }
    app_frame::guest_of(session, frame).map_or(0, u64::from)
}

pub(super) fn set_guest(frame: u64, guest: u64) -> bool {
    let Some(session) = session() else {
        return false;
    };
    let Some(frame) = window(session, frame) else {
        return false;
    };
    let is_own = {
        let windows = session.windows.lock();
        let window = windows.get(frame);
        window.is_some_and(|window| window.thread == current_thread_id())
    };
    if !is_own {
        return fails::<ERROR_ACCESS_DENIED>();
    }
    let guest = (guest != 0).then_some(guest as u32);
    let exchanged = match app_frame::exchange(session, frame, guest) {
        Ok(exchanged) => exchanged,
        Err(Refusal::NoFrame) => return fails::<ERROR_INVALID_PARAMETER>(),
        Err(Refusal::UnfitGuest) => return fails::<ERROR_INVALID_WINDOW_HANDLE>(),
    };
    if let Some(before) = exchanged.before {
        release(session, frame, before);
    }
    if let Some(guest) = exchanged.guest {
        take_in(session, frame, guest);
    }
    true
}

fn take_in(session: &Session, frame: u32, guest: u32) {
    let had_foreground = session.windows.lock().foreground == guest;
    app_frame::drop_attention(session, guest);
    let was_visible = position::show(session, guest, SHOW_HIDE);
    app_frame::set_childhood(session, guest, true);
    set_extended_style(session, guest, |style| style | EXTENDED_LAYERED);
    set_parent(guest.into(), frame.into());
    if was_visible {
        position::show(session, guest, SHOW_UNACTIVATED);
    }
    let is_active = session.windows.lock().attention().active == frame;
    if is_active {
        app_frame::tell_guest(session, guest, 1);
    } else if had_foreground {
        set_foreground(frame.into());
    }
}

fn release(session: &Session, frame: u32, guest: u32) {
    let was_active = {
        let windows = session.windows.lock();
        windows.attention().active == frame
    };
    if was_active {
        app_frame::tell_guest(session, guest, 0);
    }
    app_frame::drop_attention(session, guest);
    let was_visible = position::show(session, guest, SHOW_HIDE);
    let root = session.message_root();
    set_parent(guest.into(), root.into());
    app_frame::set_childhood(session, guest, false);
    set_extended_style(session, guest, |style| style & !EXTENDED_LAYERED);
    {
        let mut windows = session.windows.lock();
        let thread = |handle| windows.get(handle).map(|window| window.thread);
        if let (Some(own), Some(theirs)) = (thread(frame), thread(guest)) {
            windows.attentions.detach(theirs, own);
        }
    }
    if was_visible {
        position::show(session, guest, SHOW_UNACTIVATED);
    }
}
