pub(crate) mod method;

use std::collections::{BTreeMap, HashMap};

use rikka_nt_kernel::subsystem::{current_thread_id, set_last_error};
use rikka_nt_shared::Mutex;

use self::method::Methods;
use crate::classes::ClassId;
use crate::create::{self, Request};
use crate::handles::HandleKind;
use crate::layout::{input_context as field, server_info};
use crate::messages::send;
use crate::session::{DESKTOP_IDENTITY, Session};
use crate::standing::WantedStanding;
use crate::windows::{STYLE_CHILD, STYLE_DISABLED, STYLE_POPUP};

const ERROR_ACCESS_DENIED: u32 = 5;
const ERROR_INVALID_PARAMETER: u32 = 87;
const ERROR_ALREADY_INITIALIZED: u32 = 1247;

const CLASS: &str = "IME";
const TITLE: &str = "Default IME";
const CLASS_OF_WRITER: u32 = 0x1_0000;

const WM_IME_SYSTEM: u32 = 0x0287;
const ACTIVATE_CONTEXT: u64 = 0x17;
const DEACTIVATE_CONTEXT: u64 = 0x18;
const LOAD_LAYOUT: u64 = 0x21;

#[derive(Debug)]
struct Context {
    thread: u32,
    process: u32,
    at: usize,
}

#[derive(Clone, Copy, Debug, Default)]
struct Own {
    window: u32,
    context: u32,
    is_underway: bool,
    is_off: bool,
}

#[derive(Debug, Default)]
struct State {
    contexts: BTreeMap<u32, Context>,
    threads: HashMap<u32, Own>,
    off: Vec<u32>,
    hotkeys: BTreeMap<u32, ([u32; 2], u64)>,
}

#[derive(Debug, Default)]
pub(crate) struct Writers {
    state: Mutex<State>,
    pub(crate) methods: Methods,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub(crate) enum Association {
    Done = 0,
    FocusChanged = 1,
    Failed = 2,
}

impl Writers {
    pub(crate) fn create(&self, session: &Session, data: u64) -> u32 {
        let thread = current_thread_id();
        let process = rikka_nt_kernel::subsystem::process_id();
        let mut windows = session.windows.lock();
        let Some(at) = windows.heap.allocate(field::LEN) else {
            return 0;
        };
        session.desktop.clear(at, field::LEN);
        let made = windows.handles.insert(
            &session.shared,
            HandleKind::InputContext,
            at as u64,
            thread,
            DESKTOP_IDENTITY,
        );
        let Some(handle) = made else {
            windows.heap.free(at);
            return 0;
        };
        drop(windows);
        session.desktop.put(at + field::HANDLE, u64::from(handle));
        session.desktop.put(at + field::SELF, at as u64);
        session.desktop.put(at + field::DATA, data);
        let context = Context {
            thread,
            process,
            at,
        };
        self.state.lock().contexts.insert(handle, context);
        handle
    }

    pub(crate) fn destroy(&self, session: &Session, handle: u32) -> bool {
        let default = self.default_context(current_thread_id());
        let is_own = {
            let state = self.state.lock();
            let context = state.contexts.get(&handle);
            context.is_some_and(|context| context.thread == current_thread_id())
        };
        if !is_own {
            set_last_error(ERROR_ACCESS_DENIED);
            return false;
        }
        if handle == default {
            set_last_error(ERROR_INVALID_PARAMETER);
            return false;
        }
        {
            let mut windows = session.windows.lock();
            let users: Vec<u32> = windows
                .iter()
                .filter(|window| window.input_context == u64::from(handle))
                .map(|window| window.handle)
                .collect();
            for user in users {
                if let Some(window) = windows.get_mut(user) {
                    window.input_context = default.into();
                }
                windows.publish(&session.desktop, user);
            }
        }
        self.remove(session, handle);
        true
    }

    fn remove(&self, session: &Session, handle: u32) {
        let gone = self.state.lock().contexts.remove(&handle);
        if let Some(gone) = gone {
            let mut windows = session.windows.lock();
            windows.handles.remove(&session.shared, handle);
            windows.heap.free(gone.at);
        }
    }

    pub(crate) fn update(&self, session: &Session, handle: u32, what: u32, value: u64) -> bool {
        const DATA: u32 = 0;
        const WINDOW: u32 = 1;
        let state = self.state.lock();
        let Some(context) = state.contexts.get(&handle) else {
            return false;
        };
        if context.process != rikka_nt_kernel::subsystem::process_id() {
            set_last_error(ERROR_ACCESS_DENIED);
            return false;
        }
        match what {
            DATA if session.desktop.get::<u64>(context.at + field::DATA) != 0 => {
                set_last_error(ERROR_ALREADY_INITIALIZED);
                false
            }
            DATA => {
                session.desktop.put(context.at + field::DATA, value);
                true
            }
            WINDOW => {
                session.desktop.put(context.at + field::WINDOW, value);
                true
            }
            _ => false,
        }
    }

    pub(crate) fn query(&self, handle: u32, what: u32) -> u64 {
        const PROCESS: u32 = 0;
        const THREAD: u32 = 1;
        const DEFAULT_WINDOW: u32 = 2;
        const DEFAULT_CONTEXT: u32 = 3;
        let state = self.state.lock();
        let Some(context) = state.contexts.get(&handle) else {
            return 0;
        };
        let own = state.threads.get(&context.thread).copied();
        let own = own.unwrap_or_default();
        match what {
            PROCESS => context.process.into(),
            THREAD => context.thread.into(),
            DEFAULT_WINDOW => own.window.into(),
            DEFAULT_CONTEXT => own.context.into(),
            _ => {
                set_last_error(ERROR_INVALID_PARAMETER);
                0
            }
        }
    }

    pub(crate) fn list(&self, thread: Option<u32>) -> Vec<u32> {
        let process = rikka_nt_kernel::subsystem::process_id();
        let state = self.state.lock();
        let is_wanted = |context: &Context| match thread {
            Some(thread) => context.thread == thread,
            None => context.process == process,
        };
        let wanted = state.contexts.iter().filter(|entry| is_wanted(entry.1));
        wanted.map(|(handle, _)| *handle).collect()
    }

    pub(crate) fn set_hotkey(
        &self,
        identifier: u32,
        keys: [u32; 2],
        layout: u64,
        action: u32,
    ) -> bool {
        const ADD: u32 = 2;
        const REMOVE: u32 = 1;
        const FORGET_ALL: u32 = 3;
        let mut state = self.state.lock();
        match action {
            ADD => {
                state.hotkeys.insert(identifier, (keys, layout));
                true
            }
            REMOVE => state.hotkeys.remove(&identifier).is_some(),
            FORGET_ALL => {
                state.hotkeys.clear();
                true
            }
            _ => false,
        }
    }

    pub(crate) fn hotkey(&self, identifier: u32) -> Option<([u32; 2], u64)> {
        self.state.lock().hotkeys.get(&identifier).copied()
    }

    pub(crate) fn default_context(&self, thread: u32) -> u32 {
        let state = self.state.lock();
        state.threads.get(&thread).map_or(0, |own| own.context)
    }

    pub(crate) fn default_window(&self, thread: u32) -> u32 {
        let state = self.state.lock();
        state.threads.get(&thread).map_or(0, |own| own.window)
    }

    pub(crate) fn associate(
        &self,
        session: &Session,
        window: u32,
        context: u32,
        flags: u32,
    ) -> Association {
        const WITH_CHILDREN: u32 = 0x01;
        const DEFAULT: u32 = 0x10;
        const ONLY_WITH_CONTEXT: u32 = 0x20;
        let mut windows = session.windows.lock();
        let Some(thread) = windows.get(window).map(|window| window.thread) else {
            return Association::Failed;
        };
        let context = if flags & DEFAULT != 0 {
            self.default_context(thread)
        } else {
            let state = self.state.lock();
            let owner = state.contexts.get(&context).map(|context| context.thread);
            if context != 0 && owner != Some(thread) {
                set_last_error(ERROR_ACCESS_DENIED);
                return Association::Failed;
            }
            context
        };
        let mut changed = vec![window];
        if flags & WITH_CHILDREN != 0 {
            let mut at = 0;
            while let Some(parent) = changed.get(at) {
                let children = windows
                    .get(*parent)
                    .map(|window| window.children.clone())
                    .unwrap_or_default();
                changed.extend(children);
                at += 1;
            }
        }
        let focus = windows.attentions.of(thread).focus;
        let mut result = Association::Done;
        for handle in changed {
            let Some(window) = windows.get_mut(handle) else {
                continue;
            };
            let is_left = flags & ONLY_WITH_CONTEXT != 0 && window.input_context == 0;
            if window.thread != thread || is_left || window.input_context == u64::from(context) {
                continue;
            }
            window.input_context = context.into();
            windows.publish(&session.desktop, handle);
            if handle == focus {
                result = Association::FocusChanged;
            }
        }
        result
    }

    pub(crate) fn turn_off(&self, session: &Session, thread: Option<u32>) {
        let threads = match thread {
            Some(thread) => vec![thread],
            None => {
                let process = rikka_nt_kernel::subsystem::process_id();
                self.state.lock().off.push(process);
                session.threads.of_process(process)
            }
        };
        for thread in threads {
            let window = {
                let mut state = self.state.lock();
                let own = state.threads.entry(thread).or_default();
                own.is_off = true;
                std::mem::take(&mut own.window)
            };
            if window != 0 && thread == current_thread_id() {
                create::destroy(session, window);
            }
        }
    }

    fn is_wanted_for(&self, session: &Session, request: &Request) -> bool {
        const MESSAGE_PARENT: u64 = u64::MAX - 2;
        let is_child = request.style & (STYLE_CHILD | STYLE_POPUP) == STYLE_CHILD;
        if is_child || request.parent == MESSAGE_PARENT {
            return false;
        }
        let is_of_writer = {
            let windows = session.windows.lock();
            let class = windows.classes.get(request.class);
            class.is_none_or(|class| class.style & CLASS_OF_WRITER != 0)
        };
        let process = rikka_nt_kernel::subsystem::process_id();
        let state = self.state.lock();
        let own = state.threads.get(&current_thread_id()).copied();
        let own = own.unwrap_or_default();
        !is_of_writer
            && own.window == 0
            && !own.is_underway
            && !own.is_off
            && !state.off.contains(&process)
    }

    pub(crate) fn prepare_context(&self, session: &Session, request: &Request) {
        let thread = current_thread_id();
        if !self.is_wanted_for(session, request) || self.default_context(thread) != 0 {
            return;
        }
        let context = self.create(session, 0);
        self.state.lock().threads.entry(thread).or_default().context = context;
    }

    pub(crate) fn prepare(&self, session: &Session, request: &Request) {
        if !self.is_wanted_for(session, request) {
            return;
        }
        let Some((class, instance)) = class_of_writers(session) else {
            return;
        };
        let thread = current_thread_id();
        self.state
            .lock()
            .threads
            .entry(thread)
            .or_default()
            .is_underway = true;
        let made = create::create(
            session,
            Request {
                standing: WantedStanding::default(),
                app_frame: None,
                class,
                class_name: CLASS.to_owned(),
                title: Some(TITLE.to_owned()),
                style: STYLE_POPUP | STYLE_DISABLED,
                extended_style: 0,
                x: 0,
                y: 0,
                width: 0,
                height: 0,
                parent: 0,
                menu: 0,
                instance,
                parameter: 0,
            },
        );
        let window = made.unwrap_or_default();
        {
            let mut state = self.state.lock();
            let own = state.threads.entry(thread).or_default();
            own.is_underway = false;
            own.window = window;
        }
        if window != 0 {
            send(session, window, WM_IME_SYSTEM, LOAD_LAYOUT, 0);
        }
    }

    pub(crate) fn window_gone(&self, session: &Session, gone: u32) {
        let thread = current_thread_id();
        let window = self.default_window(thread);
        if window == 0 {
            return;
        }
        if window == gone {
            if let Some(own) = self.state.lock().threads.get_mut(&thread) {
                own.window = 0;
            }
            return;
        }
        let is_last = {
            let windows = session.windows.lock();
            let mut others = windows.top_levels().into_iter().filter(|top| {
                let is_own = windows.get(*top).is_some_and(|top| top.thread == thread);
                is_own && *top != window && *top != gone
            });
            others.next().is_none()
        };
        if is_last {
            create::destroy(session, window);
        }
    }

    pub(crate) fn forget_thread(&self, session: &Session, thread: u32) {
        self.state.lock().threads.remove(&thread);
        for context in self.list(Some(thread)) {
            self.remove(session, context);
        }
    }

    pub(crate) fn focus(&self, session: &Session, window: u32, has_focus: bool) {
        let thread = {
            let windows = session.windows.lock();
            let found = windows.get(window).map(|found| (found.thread, found.class));
            let Some((thread, class)) = found else {
                return;
            };
            let class = windows.classes.get(class);
            if class.is_none_or(|class| class.style & CLASS_OF_WRITER != 0) {
                return;
            }
            thread
        };
        let writer = self.default_window(thread);
        tracing::debug!(window, has_focus, writer, "focus for input methods");
        if writer != 0 {
            let what = if has_focus {
                ACTIVATE_CONTEXT
            } else {
                DEACTIVATE_CONTEXT
            };
            send(session, writer, WM_IME_SYSTEM, what, window.into());
        }
    }
}

fn class_of_writers(session: &Session) -> Option<(ClassId, u64)> {
    const PLACE: usize = 15;
    let atom = session
        .shared
        .get::<u16>(server_info::SYSTEM_CLASSES + PLACE * 2);
    let windows = session.windows.lock();
    let class = windows.classes.find(atom, 0)?;
    let instance = windows.classes.get(class)?.instance;
    Some((class, instance))
}
