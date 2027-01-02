use std::collections::HashMap;

use rikka_nt_kernel::subsystem::{User, current_thread_id, set_last_error};
use rikka_nt_shared::Mutex;

use super::{session, window};
use crate::create::{self, Request};
use crate::session::Session;
use crate::standing::WantedStanding;
use crate::windows::STYLE_POPUP;

const DONE: u32 = 0;
const INVALID_PARAMETER: u32 = 0x4006;
const SYSTEM_ERROR: u32 = 0x400f;

#[derive(Clone, Copy, Debug)]
struct Instance {
    thread: u32,
    window: u32,
    monitors: u32,
}

static INSTANCES: std::sync::LazyLock<Mutex<HashMap<u64, Instance>>> =
    std::sync::LazyLock::new(Mutex::default);

const MONITORS: u32 = 0xff00_0000;

fn all_monitors() -> u32 {
    let instances = INSTANCES.lock();
    let monitors = instances.values().map(|instance| instance.monitors);
    monitors.fold(0, |all, monitors| all | monitors)
}

fn make_window(session: &Session, parameter: u64) -> Option<u32> {
    const CLASS: &str = "DDEMLEvent";
    let class = session.exchange_class()?;
    let request = Request {
        standing: WantedStanding::default(),
        app_frame: None,
        class,
        class_name: CLASS.to_owned(),
        title: None,
        style: STYLE_POPUP,
        extended_style: 0,
        x: 0,
        y: 0,
        width: 0,
        height: 0,
        parent: 0,
        menu: 0,
        instance: 0,
        parameter,
    };
    create::create(session, request).ok()
}

pub(super) fn begin(
    instance: User<u64>,
    window: User<u64>,
    monitored: User<u32>,
    flags: u32,
    data: u64,
) -> u32 {
    let Some(session) = session() else {
        return SYSTEM_ERROR;
    };
    let Some(made) = make_window(session, data) else {
        return SYSTEM_ERROR;
    };
    let handle = u64::from(made);
    let entry = Instance {
        thread: current_thread_id(),
        window: made,
        monitors: flags & MONITORS,
    };
    INSTANCES.lock().insert(handle, entry);
    let told = instance
        .write(handle)
        .and_then(|()| window.write(handle))
        .and_then(|()| monitored.write(all_monitors()));
    match told {
        Ok(()) => DONE,
        Err(_) => {
            end(handle);
            INVALID_PARAMETER
        }
    }
}

pub(super) fn end(instance: u64) -> bool {
    let known = {
        let mut instances = INSTANCES.lock();
        match instances.get(&instance) {
            Some(known) if known.thread == current_thread_id() => instances.remove(&instance),
            _ => None,
        }
    };
    match (session(), known) {
        (Some(session), Some(known)) => {
            create::destroy(session, known.window);
            true
        }
        _ => false,
    }
}

pub(super) fn change(instance: u64, monitored: User<u32>, flags: u32) -> u32 {
    {
        let mut instances = INSTANCES.lock();
        let Some(known) = instances.get_mut(&instance) else {
            return INVALID_PARAMETER;
        };
        known.monitors = flags & MONITORS;
    }
    match monitored.write(all_monitors()) {
        Ok(()) => DONE,
        Err(_) => INVALID_PARAMETER,
    }
}

pub(super) fn tell(_event: User<u8>) -> u32 {
    DONE
}

pub(super) fn impersonate(client: u64, server: u64) -> bool {
    const ERROR_INVALID_WINDOW_HANDLE: u32 = 1400;
    let is_known = session().is_some_and(|session| {
        let mut both = [client, server].into_iter();
        both.all(|handle| window(session, handle).is_some())
    });
    if !is_known {
        set_last_error(ERROR_INVALID_WINDOW_HANDLE);
    }
    is_known
}
