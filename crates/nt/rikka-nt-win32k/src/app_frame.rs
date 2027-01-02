use crate::activation;
use crate::messages::{Parcel, WM_KILLFOCUS, notify};
use crate::session::Session;
use crate::windows::{STYLE_CHILD, STYLE_POPUP};

pub(crate) const WM_FRAME_ACTIVATED: u32 = 0x0349;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct AppFrame {
    guest: u32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Refusal {
    NoFrame,
    UnfitGuest,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Exchange {
    pub(crate) before: Option<u32>,
    pub(crate) guest: Option<u32>,
}

pub(crate) fn guest_of(session: &Session, frame: u32) -> Option<u32> {
    let windows = session.windows.lock();
    let guest = windows.get(frame)?.app_frame?.guest;
    windows
        .get(guest)
        .is_some_and(|guest| guest.parent == frame)
        .then_some(guest)
}

pub(crate) fn exchange(
    session: &Session,
    frame: u32,
    guest: Option<u32>,
) -> Result<Exchange, Refusal> {
    let before = guest_of(session, frame);
    let mut windows = session.windows.lock();
    let thread = windows
        .get(frame)
        .filter(|window| window.app_frame.is_some())
        .map(|window| window.thread)
        .ok_or(Refusal::NoFrame)?;
    if let Some(guest) = guest {
        let is_fit = windows
            .get(guest)
            .is_some_and(|window| window.parent != frame && window.thread != thread);
        if !is_fit {
            return Err(Refusal::UnfitGuest);
        }
    }
    if let Some(window) = windows.get_mut(frame) {
        window.app_frame = Some(AppFrame {
            guest: guest.unwrap_or_default(),
        });
    }
    Ok(Exchange { before, guest })
}

pub(crate) fn tell_guest(session: &Session, guest: u32, how: u64) {
    notify(session, guest, Parcel::words(WM_FRAME_ACTIVATED, how, 0));
}

pub(crate) fn drop_attention(session: &Session, guest: u32) {
    let (was_active, had_focus) = {
        let mut windows = session.windows.lock();
        let Some(thread) = windows.get(guest).map(|window| window.thread) else {
            return;
        };
        windows.attentions.change(thread, |attention| {
            let found = (attention.active == guest, attention.focus == guest);
            if found.0 {
                attention.active = 0;
            }
            if found.1 {
                attention.focus = 0;
            }
            found
        })
    };
    if was_active {
        tell_guest(session, guest, 0);
    }
    if had_focus {
        notify(session, guest, Parcel::words(WM_KILLFOCUS, 0, 0));
    }
}

pub(crate) fn set_childhood(session: &Session, guest: u32, is_child: bool) {
    let mut windows = session.windows.lock();
    if let Some(window) = windows.get_mut(guest) {
        let (gained, lost) = if is_child {
            (STYLE_CHILD, STYLE_POPUP)
        } else {
            (STYLE_POPUP, STYLE_CHILD)
        };
        window.style = window.style & !lost | gained;
    }
    windows.publish(&session.desktop, guest);
}

pub(crate) fn take_focus(session: &Session, guest: u32) {
    let parent = {
        let windows = session.windows.lock();
        windows.get(guest).map(|window| window.parent)
    };
    if parent.is_some_and(|parent| guest_of(session, parent) == Some(guest)) {
        activation::focus(session, guest);
    }
}
