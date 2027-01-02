use rikka_nt_kernel::subsystem::{User, process_id, set_last_error};

use super::{refusals, session, window};
use crate::session::Session;
use crate::shell_hooks::shell_news;
use crate::windows::ShellRole;

const ERROR_ACCESS_DENIED: u32 = 5;

fn with_window(handle: u64, act: impl FnOnce(&Session, u32)) -> bool {
    let Some(session) = session() else {
        return false;
    };
    let Some(handle) = window(session, handle) else {
        return false;
    };
    act(session, handle);
    true
}

fn assign(role: ShellRole, handle: u64) -> bool {
    let Some(session) = session() else {
        return false;
    };
    let handle = match handle {
        0 => 0,
        handle => match window(session, handle) {
            Some(handle) => handle,
            None => return false,
        },
    };
    let is_assigned =
        session
            .windows
            .lock()
            .assign_shell_role(&session.shared, &session.desktop, role, handle);
    if is_assigned && role == ShellRole::TaskManager {
        session.shell_hooks.set_task_manager(session, handle);
    }
    is_assigned
}

pub(super) fn set_window(handle: u64, _list: u64) -> bool {
    assign(ShellRole::Shell, handle)
}

pub(super) fn set_program_manager(handle: u64) -> bool {
    assign(ShellRole::ProgramManager, handle)
}

pub(super) fn set_task_manager(handle: u64) -> bool {
    assign(ShellRole::TaskManager, handle)
}

pub(super) fn listen(handle: u64) -> bool {
    with_window(handle, |session, handle| {
        session.shell_hooks.listen(session, handle);
    })
}

pub(super) fn leave(handle: u64) -> bool {
    with_window(handle, |session, handle| session.shell_hooks.leave(handle))
}

pub(super) fn note_layout(handle: u64) -> bool {
    with_window(handle, |session, handle| {
        let news = shell_news::LAID_OUT;
        session.shell_hooks.tell_shell(session, news, handle);
    })
}

pub(super) fn acquire_access(to: User<u64>) -> bool {
    let Some(session) = session() else {
        return false;
    };
    let Ok(key) = session.shell_access.grant(process_id()) else {
        set_last_error(ERROR_ACCESS_DENIED);
        return false;
    };
    to.write(key.get()).is_ok()
}

pub(super) fn enable_access(key: u64, _is_enabled: u32) -> bool {
    let is_right =
        session().is_some_and(|session| session.shell_access.opens_with(process_id(), key));
    is_right || refusals::fails::<ERROR_ACCESS_DENIED>()
}

pub(super) fn set_band(handle: u64, _after: u64, band: u32) -> bool {
    with_window(handle, |session, handle| {
        let mut windows = session.windows.lock();
        if let Some(window) = windows.get_mut(handle) {
            window.standing.band = band;
        }
        windows.publish(&session.desktop, handle);
    })
}

fn is_caller() -> bool {
    session().is_some_and(|session| session.shell_access.is_of(process_id()))
}

pub(super) fn may<const ERROR: u32>() -> bool {
    is_caller() || refusals::fails::<ERROR>()
}

pub(super) fn may_for_window<const ERROR: u32>(handle: u64) -> bool {
    if is_caller() {
        with_window(handle, |_, _| {})
    } else {
        refusals::fails_for_window::<ERROR>(handle)
    }
}
