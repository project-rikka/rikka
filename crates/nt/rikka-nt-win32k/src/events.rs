use rikka_nt_kernel::subsystem::{call_user, current_thread_id, process_id};
use rikka_nt_shared::Mutex;

use crate::layout::server_info;
use crate::messages::milliseconds;
use crate::session::Session;
use crate::tasks::Task;

const CLIENT_CALL_EVENT: u32 = 88;
const FIRST_HANDLE: u64 = 0x4_0001;

const SKIPS_OWN_THREAD: u32 = 1;
const SKIPS_OWN_PROCESS: u32 = 2;
const IS_IN_CONTEXT: u32 = 4;

pub(crate) mod event {
    pub(crate) const FOREGROUND: u32 = 0x03;
    pub(crate) const MENU_BEGAN: u32 = 0x04;
    pub(crate) const MENU_ENDED: u32 = 0x05;
    pub(crate) const POPUP_BEGAN: u32 = 0x06;
    pub(crate) const POPUP_ENDED: u32 = 0x07;
    pub(crate) const CAPTURE_BEGAN: u32 = 0x08;
    pub(crate) const CAPTURE_ENDED: u32 = 0x09;
    pub(crate) const MINIMIZE_BEGAN: u32 = 0x16;
    pub(crate) const MINIMIZE_ENDED: u32 = 0x17;
    pub(crate) const CREATED: u32 = 0x8000;
    pub(crate) const DESTROYED: u32 = 0x8001;
    pub(crate) const SHOWN: u32 = 0x8002;
    pub(crate) const HIDDEN: u32 = 0x8003;
    pub(crate) const REORDERED: u32 = 0x8004;
    pub(crate) const FOCUSED: u32 = 0x8005;
    pub(crate) const STATE_CHANGED: u32 = 0x800a;
    pub(crate) const PLACE_CHANGED: u32 = 0x800b;
    pub(crate) const NAME_CHANGED: u32 = 0x800c;
    pub(crate) const PARENT_CHANGED: u32 = 0x800f;
    pub(crate) const KEYBOARD_CAME: u32 = 0x8000_0002;
    pub(crate) const KEYBOARD_WENT: u32 = 0x8000_0003;
}

pub(crate) mod object {
    pub(crate) const WINDOW: i32 = 0;
    pub(crate) const CLIENT: i32 = -4;
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct EventHook {
    pub(crate) first: u32,
    pub(crate) last: u32,
    pub(crate) routine: u64,
    pub(crate) process: u32,
    pub(crate) thread: u32,
    pub(crate) flags: u32,
}

#[derive(Clone, Copy, Debug)]
struct Installed {
    handle: u64,
    owner: u32,
    process: u32,
    hook: EventHook,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Event {
    pub(crate) number: u32,
    pub(crate) window: u64,
    pub(crate) object: i32,
    pub(crate) child: i32,
}

#[derive(Debug, Default)]
struct State {
    installed: Vec<Installed>,
    made: u64,
}

#[derive(Debug, Default)]
pub(crate) struct EventHooks(Mutex<State>);

impl EventHooks {
    pub(crate) fn install(&self, session: &Session, hook: EventHook) -> u64 {
        let mut state = self.0.lock();
        let handle = FIRST_HANDLE + state.made * 2;
        state.made += 1;
        state.installed.push(Installed {
            handle,
            owner: current_thread_id(),
            process: process_id(),
            hook,
        });
        publish(session, &state);
        handle
    }

    pub(crate) fn uninstall(&self, session: &Session, handle: u64) -> bool {
        let mut state = self.0.lock();
        let before = state.installed.len();
        state.installed.retain(|hook| hook.handle != handle);
        publish(session, &state);
        state.installed.len() < before
    }

    pub(crate) fn forget_thread(&self, session: &Session, thread: u32) {
        let mut state = self.0.lock();
        state.installed.retain(|hook| hook.owner != thread);
        publish(session, &state);
    }

    pub(crate) fn notify(&self, session: &Session, event: Event) {
        self.notify_at(session, event, milliseconds());
    }

    pub(crate) fn notify_at(&self, session: &Session, event: Event, time: u32) {
        let (thread, process) = (current_thread_id(), process_id());
        let is_wanted = |installed: &&Installed| {
            let hook = &installed.hook;
            let is_own_thread = installed.owner == thread;
            let is_own_process = installed.process == process;
            (hook.first..=hook.last).contains(&event.number)
                && (hook.thread == 0 || hook.thread == thread)
                && (hook.process == 0 || hook.process == process)
                && !(is_own_thread && hook.flags & SKIPS_OWN_THREAD != 0)
                && !(is_own_process && hook.flags & SKIPS_OWN_PROCESS != 0)
        };
        let hooks = {
            let state = self.0.lock();
            let wanted = state.installed.iter().filter(is_wanted);
            wanted.copied().collect::<Vec<_>>()
        };
        for installed in hooks {
            let notice = Notice {
                handle: installed.handle,
                routine: installed.hook.routine,
                event,
                thread,
                time,
            };
            if installed.hook.flags & IS_IN_CONTEXT != 0 && installed.process == process {
                notice.deliver();
            } else if let Some(owner) = session.threads.get(installed.owner) {
                owner.queue.post_task(Task::Event(notice));
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Notice {
    handle: u64,
    routine: u64,
    event: Event,
    thread: u32,
    time: u32,
}

impl Notice {
    pub(crate) fn of_nothing(routine: u64) -> Self {
        Self {
            handle: 0,
            routine,
            event: Event {
                number: 0,
                window: 0,
                object: object::WINDOW,
                child: 0,
            },
            thread: current_thread_id(),
            time: milliseconds(),
        }
    }

    pub(crate) fn deliver(self) {
        let Event {
            number,
            window,
            object,
            child,
        } = self.event;
        let words = [
            self.routine,
            self.handle,
            number.into(),
            window,
            u64::from(object as u32) | u64::from(child as u32) << 32,
            u64::from(self.thread) | u64::from(self.time) << 32,
        ];
        let arguments: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        if let Err(status) = call_user(CLIENT_CALL_EVENT, arguments.len(), |_| arguments) {
            tracing::debug!(%status, "event hook failed");
        }
    }
}

pub(crate) fn raise(session: &Session, number: u32, window: u32, object: i32) {
    if object == object::WINDOW {
        session.shell_hooks.hear(session, number, window);
    }
    if session.shared.get::<u32>(server_info::EVENT_CATEGORIES) == 0 {
        return;
    }
    let event = Event {
        number,
        window: window.into(),
        object,
        child: 0,
    };
    session.event_hooks.notify(session, event);
}

fn publish(session: &Session, state: &State) {
    let categories = if state.installed.is_empty() {
        0u32
    } else {
        u32::MAX
    };
    session
        .shared
        .put(server_info::EVENT_CATEGORIES, categories);
}
