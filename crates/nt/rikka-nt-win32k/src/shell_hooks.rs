use std::collections::HashSet;

use rikka_nt_shared::Mutex;

use crate::events::event;
use crate::messages::post;
use crate::session::Session;
use crate::windows::{
    EXTENDED_APP_WINDOW, EXTENDED_NO_ACTIVATE, EXTENDED_TOOL_WINDOW, STYLE_VISIBLE, Window,
};

const MESSAGE: &str = "SHELLHOOK";

pub(crate) mod news {
    pub(crate) const CREATED: u64 = 1;
    pub(crate) const GONE: u64 = 2;
    pub(crate) const ACTIVATED: u64 = 4;
    pub(crate) const REDRAWN: u64 = 6;
    pub(crate) const FLASHES: u64 = 0x8006;
}

pub(crate) mod shell_news {
    pub(crate) const SHOWN: u64 = 0x11;
    pub(crate) const DESTROYED: u64 = 0x12;
    pub(crate) const ACTIVATED: u64 = 0x13;
    pub(crate) const HIDDEN: u64 = 0x16;
    pub(crate) const PLACED: u64 = 0x1f;
    pub(crate) const THAWED: u64 = 0x24;
    pub(crate) const LAID_OUT: u64 = 0x26;
}

#[derive(Debug, Default)]
struct Audience {
    message: u32,
    listeners: Vec<u32>,
    task_manager: u32,
    introduced: HashSet<u32>,
}

#[derive(Debug, Default)]
pub(crate) struct ShellHooks(Mutex<Audience>);

fn is_task(session: &Session, window: &Window) -> bool {
    let style = window.extended_style;
    let is_plain = style & (EXTENDED_TOOL_WINDOW | EXTENDED_NO_ACTIVATE) == 0 && window.owner == 0;
    window.parent == session.root() && (style & EXTENDED_APP_WINDOW != 0 || is_plain)
}

impl ShellHooks {
    pub(crate) fn listen(&self, session: &Session, window: u32) {
        let message = session.windows.lock().atoms.add(MESSAGE).into();
        let mut audience = self.0.lock();
        audience.message = message;
        if !audience.listeners.contains(&window) {
            audience.listeners.push(window);
        }
    }

    pub(crate) fn leave(&self, window: u32) {
        self.0.lock().listeners.retain(|known| *known != window);
    }

    pub(crate) fn set_task_manager(&self, session: &Session, window: u32) {
        let message = session.windows.lock().atoms.add(MESSAGE).into();
        let mut audience = self.0.lock();
        audience.message = message;
        audience.task_manager = window;
    }

    pub(crate) fn forget_window(&self, window: u32) {
        let mut audience = self.0.lock();
        audience.listeners.retain(|known| *known != window);
        audience.introduced.remove(&window);
        if audience.task_manager == window {
            audience.task_manager = 0;
        }
    }

    pub(crate) fn tell(&self, session: &Session, news: u64, window: u32) {
        let (message, listeners) = {
            let audience = self.0.lock();
            (audience.message, audience.listeners.clone())
        };
        for listener in listeners {
            post(session, listener, message, news, window.into());
        }
    }

    pub(crate) fn tell_shell(&self, session: &Session, news: u64, window: u32) {
        let (message, task_manager) = {
            let mut audience = self.0.lock();
            if matches!(news, shell_news::SHOWN | shell_news::ACTIVATED) {
                audience.introduced.insert(window);
            }
            if audience.task_manager == 0 || !audience.introduced.contains(&window) {
                return;
            }
            (audience.message, audience.task_manager)
        };
        if session.shell_access.is_granted() {
            post(session, task_manager, message, news, window.into());
        }
    }

    pub(crate) fn hear(&self, session: &Session, number: u32, handle: u32) {
        {
            let audience = self.0.lock();
            if audience.listeners.is_empty() && audience.task_manager == 0 {
                return;
            }
        }
        let Some((is_task, is_owned, is_visible)) =
            session.windows.lock().get(handle).map(|window| {
                let is_visible = window.style & STYLE_VISIBLE != 0;
                (is_task(session, window), window.owner != 0, is_visible)
            })
        else {
            return;
        };
        match number {
            event::SHOWN if is_task => {
                self.tell_shell(session, shell_news::SHOWN, handle);
                self.tell(session, news::CREATED, handle);
            }
            event::HIDDEN if is_task => {
                self.tell_shell(session, shell_news::HIDDEN, handle);
                self.tell(session, news::GONE, handle);
            }
            event::DESTROYED => {
                self.tell_shell(session, shell_news::DESTROYED, handle);
            }
            event::FOREGROUND if is_visible => {
                if is_task {
                    self.tell(session, news::ACTIVATED, handle);
                }
                if !is_owned {
                    self.tell_shell(session, shell_news::ACTIVATED, handle);
                }
            }
            event::NAME_CHANGED if is_task && is_visible => {
                self.tell(session, news::REDRAWN, handle);
            }
            _ => {}
        }
    }
}
