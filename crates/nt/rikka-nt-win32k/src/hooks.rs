use std::sync::atomic::{AtomicU32, Ordering};

use rikka_nt_abi::NtStatus;
use rikka_nt_kernel::subsystem::{
    User, call_user, copy_in, copy_out, current_thread_id, process_id,
};
use rikka_nt_shared::Mutex;

use crate::handles::HandleKind;
use crate::layout::client_info;
use crate::messages::{Message, bytes_of, call_through};
use crate::session::Session;
use crate::threads::{self, ThreadState, client_field};

pub(crate) const MESSAGE_FILTER: i32 = -1;
pub(crate) const KEYBOARD: i32 = 2;
pub(crate) const GET_MESSAGE: i32 = 3;
pub(crate) const CALL_WINDOW: i32 = 4;
pub(crate) const COMPUTER_TRAINING: i32 = 5;
pub(crate) const SYSTEM_MESSAGE_FILTER: i32 = 6;
pub(crate) const MOUSE: i32 = 7;
pub(crate) const CALL_WINDOW_RETURN: i32 = 12;
pub(crate) const KEYBOARD_LOW_LEVEL: i32 = 13;
pub(crate) const MOUSE_LOW_LEVEL: i32 = 14;

const TRAINING_CREATE: u32 = 3;
pub(crate) const TRAINING_DESTROY: u32 = 4;
const TRAINING_ACTIVATE: u32 = 5;

const RUN_CALL_WINDOW: usize = 17;
const RUN_CALL_WINDOW_RETURN: usize = 18;
const RUN_HOOK: usize = 19;

mod callback {
    pub(super) const WORD: u32 = 40;
    pub(super) const ACTIVATE: u32 = 41;
    pub(super) const CREATE: u32 = 42;
    pub(super) const MOUSE: u32 = 44;
    pub(super) const KEYBOARD_LOW_LEVEL: u32 = 45;
    pub(super) const MOUSE_LOW_LEVEL: u32 = 46;
    pub(super) const MESSAGE: u32 = 47;
}

const MOUSE_LEN: usize = 0x28;
const ACTIVATE_LEN: usize = 0x10;
const CREATE_LEN: usize = 0x50;
pub(crate) const KEY_LEN: usize = 0x18;
pub(crate) const POINTING_LEN: usize = 0x20;

#[derive(Clone, Copy, Debug, Default)]
struct Hook {
    handle: u32,
    kind: i32,
    routine: u64,
    is_ansi: bool,
    thread: Option<u32>,
    process: u32,
    owner: u32,
}

impl Hook {
    fn is_own(&self, kind: i32, routine: u64) -> bool {
        self.process == process_id() && self.kind == kind && self.routine == routine
    }

    fn is_for(&self, thread: u32) -> bool {
        self.process == process_id() && self.thread.is_none_or(|wanted| wanted == thread)
    }
}

#[derive(Debug, Default)]
pub(crate) struct Hooks(Mutex<Vec<Hook>>);

#[derive(Clone, Debug)]
pub(crate) enum Data {
    Word(u64),
    Message(Message),
    Mouse([u8; MOUSE_LEN]),
    Activate([u8; ACTIVATE_LEN]),
    Create(Creation),
    LowKey([u8; KEY_LEN]),
    LowPointing([u8; POINTING_LEN]),
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Creation {
    pub(crate) arguments: Vec<u8>,
    pub(crate) behind: u64,
    pub(crate) names: Option<[Vec<u8>; 2]>,
}

const TITLE_AT: usize = 0x38;
const CLASS_AT: usize = 0x40;

impl Data {
    fn read(kind: i32, code: u32, long: u64) -> Result<Self, NtStatus> {
        fn bytes<const N: usize>(at: u64) -> Result<[u8; N], NtStatus> {
            let mut bytes = [0; N];
            copy_in(at, &mut bytes)?;
            Ok(bytes)
        }
        Ok(match (kind, code) {
            (GET_MESSAGE | MESSAGE_FILTER | SYSTEM_MESSAGE_FILTER, _) => {
                Self::Message(User::new(long).read()?)
            }
            (MOUSE, _) => Self::Mouse(bytes(long)?),
            (KEYBOARD_LOW_LEVEL, _) => Self::LowKey(bytes(long)?),
            (MOUSE_LOW_LEVEL, _) => Self::LowPointing(bytes(long)?),
            (COMPUTER_TRAINING, TRAINING_ACTIVATE) => Self::Activate(bytes(long)?),
            (COMPUTER_TRAINING, TRAINING_CREATE) => {
                let [create, behind]: [u64; 2] = User::new(long).read()?;
                Self::Create(Creation {
                    arguments: bytes::<CREATE_LEN>(create)?.to_vec(),
                    behind,
                    names: None,
                })
            }
            _ => Self::Word(long),
        })
    }

    fn write_back(&self, long: u64) -> Result<(), NtStatus> {
        match self {
            Self::Message(message) => User::new(long).write(*message),
            Self::Create(creation) => {
                let at: u64 = User::new(long).read()?;
                copy_out(at, &creation.arguments)?;
                User::new(long + 8).write(creation.behind)
            }
            _ => Ok(()),
        }
    }
}

impl Hooks {
    pub(crate) fn install(
        &self,
        session: &Session,
        kind: i32,
        routine: u64,
        thread: Option<u32>,
        is_ansi: bool,
    ) -> u32 {
        let handle =
            session
                .windows
                .lock()
                .handles
                .insert(&session.shared, HandleKind::Hook, 0, 0, 0);
        let Some(handle) = handle else {
            return 0;
        };
        self.0.lock().insert(
            0,
            Hook {
                handle,
                kind,
                routine,
                is_ansi,
                thread,
                process: process_id(),
                owner: current_thread_id(),
            },
        );
        self.publish(session);
        handle
    }

    pub(crate) fn uninstall(&self, session: &Session, handle: u32) -> bool {
        let mut hooks = self.0.lock();
        let before = hooks.len();
        hooks.retain(|hook| hook.handle != handle);
        if hooks.len() == before {
            return false;
        }
        drop(hooks);
        let mut windows = session.windows.lock();
        windows.handles.remove(&session.shared, handle);
        drop(windows);
        self.publish(session);
        true
    }

    pub(crate) fn uninstall_routine(&self, session: &Session, kind: i32, routine: u64) -> bool {
        let found = self
            .0
            .lock()
            .iter()
            .find(|hook| hook.is_own(kind, routine))
            .map(|hook| hook.handle);
        found.is_some_and(|handle| self.uninstall(session, handle))
    }

    pub(crate) fn forget_thread(&self, session: &Session, thread: u32) {
        let gone: Vec<u32> = {
            let mut hooks = self.0.lock();
            let is_gone = |hook: &Hook| hook.owner == thread || hook.thread == Some(thread);
            hooks
                .extract_if(.., |hook| is_gone(hook))
                .map(|hook| hook.handle)
                .collect()
        };
        let mut windows = session.windows.lock();
        for handle in gone {
            windows.handles.remove(&session.shared, handle);
        }
    }

    fn publish(&self, session: &Session) {
        for thread in session.threads.of_process(process_id()) {
            let kinds = self.kinds_for(thread);
            if let Err(status) = threads::set_hooks(thread, kinds) {
                tracing::debug!(%status, thread, "failed to publish hooks");
            }
        }
    }

    pub(crate) fn owner_of(&self, kind: i32) -> Option<u32> {
        let hooks = self.0.lock();
        hooks
            .iter()
            .find(|hook| hook.kind == kind && hook.process == process_id())
            .map(|hook| hook.owner)
    }

    pub(crate) fn kinds_for(&self, thread: u32) -> u32 {
        self.0
            .lock()
            .iter()
            .filter(|hook| hook.is_for(thread))
            .fold(0, |kinds, hook| kinds | 1 << (hook.kind + 1))
    }

    fn next(&self, kind: i32, after: Option<u32>) -> Option<Hook> {
        let thread = current_thread_id();
        let hooks = self.0.lock();
        let start = match after {
            Some(handle) => hooks.iter().position(|hook| hook.handle == handle)? + 1,
            None => 0,
        };
        hooks[start..]
            .iter()
            .find(|hook| hook.kind == kind && hook.is_for(thread))
            .copied()
    }

    fn after_current(&self, thread: &ThreadState) -> Option<Hook> {
        let current = thread.current_hook.load(Ordering::Relaxed);
        let kind = {
            let hooks = self.0.lock();
            hooks.iter().find(|hook| hook.handle == current)?.kind
        };
        self.next(kind, Some(current))
    }
}

pub(crate) fn has(kind: i32) -> bool {
    let kinds: u32 = client_field(client_info::HOOKS).read().unwrap_or_default();
    kinds & 1 << (kind + 1) != 0
}

pub(crate) fn run(
    session: &Session,
    kind: i32,
    code: u32,
    wide: u64,
    data: &mut Data,
) -> Option<u64> {
    if !has(kind) {
        return None;
    }
    let hook = session.hooks.next(kind, None)?;
    Some(run_one(session, hook, code, wide, data))
}

pub(crate) fn run_low_level(session: &Session, kind: i32, wide: u64, data: &mut Data) -> u64 {
    const ACTION: u32 = 0;
    session
        .hooks
        .next(kind, None)
        .map_or(0, |hook| run_one(session, hook, ACTION, wide, data))
}

pub(crate) fn run_next(session: &Session, code: u32, wide: u64, long: u64) -> u64 {
    let Ok(thread) = threads::current(session) else {
        return 0;
    };
    let Some(next) = session.hooks.after_current(&thread) else {
        return 0;
    };
    let Ok(mut data) = Data::read(next.kind, code, long) else {
        return 0;
    };
    let answer = run_one(session, next, code, wide, &mut data);
    if let Err(status) = data.write_back(long) {
        tracing::debug!(%status, "failed to hand back hook data");
    }
    answer
}

struct Running<'a> {
    current: &'a AtomicU32,
    outer: u32,
    outer_told: (u64, u32),
}

fn tell_client(hook: u64, how: u32) {
    let _ = client_field(client_info::CURRENT_HOOK).write(hook);
    let _ = client_field(client_info::HOOK_KIND).write(how);
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.current.store(self.outer, Ordering::Relaxed);
        tell_client(self.outer_told.0, self.outer_told.1);
    }
}

impl<'a> Running<'a> {
    fn start(thread: &'a ThreadState, hook: Hook) -> Self {
        let outer_told = (
            client_field(client_info::CURRENT_HOOK)
                .read()
                .unwrap_or_default(),
            client_field(client_info::HOOK_KIND)
                .read()
                .unwrap_or_default(),
        );
        tell_client(
            hook.handle.into(),
            (hook.kind as u32) << 16 | u32::from(hook.is_ansi),
        );
        Self {
            outer: thread.current_hook.swap(hook.handle, Ordering::Relaxed),
            current: &thread.current_hook,
            outer_told,
        }
    }
}

fn run_one(session: &Session, hook: Hook, code: u32, wide: u64, data: &mut Data) -> u64 {
    let (Ok(thread), Ok(dispatch)) = (threads::current(session), session.client_routine(RUN_HOOK))
    else {
        return 0;
    };
    let _running = Running::start(&thread, hook);
    call(hook, dispatch, code, wide, data).unwrap_or_else(|status| {
        tracing::debug!(%status, kind = hook.kind, "hook failed");
        0
    })
}

pub(crate) fn run_framework(routine: u64, kind: i32, wide: u64, data: &mut Data) -> u64 {
    let hook = Hook {
        kind,
        ..Hook::default()
    };
    call(hook, routine, 0, wide, data).unwrap_or_else(|status| {
        tracing::debug!(%status, kind, "text services failed");
        0
    })
}

pub(crate) fn run_next_around_window(session: &Session, message: &Message) -> u64 {
    let Ok(thread) = threads::current(session) else {
        return 0;
    };
    let Some(hook) = session.hooks.after_current(&thread) else {
        return 0;
    };
    let Ok(dispatch) = session.client_routine(window_dispatch(hook.kind)) else {
        return 0;
    };
    let _running = Running::start(&thread, hook);
    call_through(
        session,
        message.window as u32,
        message,
        (hook.routine, dispatch),
    )
}

fn window_dispatch(kind: i32) -> usize {
    if kind == CALL_WINDOW_RETURN {
        RUN_CALL_WINDOW_RETURN
    } else {
        RUN_CALL_WINDOW
    }
}

pub(crate) fn around_window(session: &Session, kind: i32, run: impl FnOnce((u64, u64))) {
    if !has(kind) {
        return;
    }
    let (Some(hook), Ok(thread), Ok(dispatch)) = (
        session.hooks.next(kind, None),
        threads::current(session),
        session.client_routine(window_dispatch(kind)),
    ) else {
        return;
    };
    let _running = Running::start(&thread, hook);
    run((hook.routine, dispatch));
}

fn call(hook: Hook, dispatch: u64, code: u32, wide: u64, data: &mut Data) -> Result<u64, NtStatus> {
    const CREATE_AT: u64 = 0x40;
    let code = (hook.kind as u32) << 16 | code;
    let mut names_at = Vec::new();
    let mut block = Vec::new();
    let push = |block: &mut Vec<u8>, words: &[u64]| {
        for word in words {
            block.extend(word.to_le_bytes());
        }
    };
    let head = [code.into(), wide, hook.routine, dispatch];
    let (number, data_at, data_len) = match &*data {
        Data::Word(long) => {
            push(&mut block, &head);
            push(&mut block, &[0, *long]);
            (callback::WORD, 0, 0)
        }
        Data::Message(message) => {
            push(&mut block, &head);
            block.extend(bytes_of(message));
            push(&mut block, &[0]);
            (callback::MESSAGE, 0x20, size_of::<Message>())
        }
        Data::Mouse(mouse) => {
            push(&mut block, &head);
            push(&mut block, &[0]);
            block.extend(mouse);
            (callback::MOUSE, 0, 0)
        }
        Data::LowKey(key) => {
            push(&mut block, &head);
            block.extend(key);
            (callback::KEYBOARD_LOW_LEVEL, 0, 0)
        }
        Data::LowPointing(pointing) => {
            push(&mut block, &head);
            block.extend(pointing);
            (callback::MOUSE_LOW_LEVEL, 0, 0)
        }
        Data::Activate(activate) => {
            push(&mut block, &[code.into(), wide]);
            block.extend(activate);
            push(&mut block, &[hook.routine, dispatch]);
            (callback::ACTIVATE, 0, 0)
        }
        Data::Create(creation) => {
            push(&mut block, &[0; 6]);
            push(&mut block, &[code.into(), wide]);
            block.extend(&creation.arguments);
            push(
                &mut block,
                &[creation.behind, hook.routine, hook.is_ansi.into()],
            );
            for name in creation.names.iter().flatten() {
                names_at.push(block.len());
                block.extend(name);
                block.resize(block.len().next_multiple_of(8), 0);
            }
            (callback::CREATE, CREATE_AT, CREATE_LEN + 8)
        }
    };
    let mut block_at = 0;
    let answer = call_user(number, block.len(), |at| {
        block_at = at;
        for (field, name_at) in [TITLE_AT, CLASS_AT].into_iter().zip(names_at) {
            let field = CREATE_AT as usize + field;
            let address = at + name_at as u64;
            block[field..field + 8].copy_from_slice(&address.to_le_bytes());
        }
        block
    })?;
    if data_len > 0 {
        let mut changed = vec![0; data_len];
        copy_in(block_at + data_at, &mut changed)?;
        match data {
            Data::Message(message) => {
                *message = unsafe { changed.as_ptr().cast::<Message>().read_unaligned() };
            }
            Data::Create(creation) => {
                creation.arguments.copy_from_slice(&changed[..CREATE_LEN]);
                creation.behind = u64::from_le_bytes(
                    changed[CREATE_LEN..]
                        .try_into()
                        .map_err(|_| NtStatus::INVALID_PARAMETER)?,
                );
            }
            _ => {}
        }
    }
    Ok(answer
        .first_chunk()
        .map_or(0, |bytes| u64::from_le_bytes(*bytes)))
}

pub(crate) fn allows(session: &Session, code: u32, wide: u64, long: u64) -> bool {
    run(
        session,
        COMPUTER_TRAINING,
        code,
        wide,
        &mut Data::Word(long),
    )
    .is_none_or(|answer| answer == 0)
}

pub(crate) fn allows_activation(
    session: &Session,
    window: u32,
    is_click: bool,
    before: u32,
) -> bool {
    let mut activate = [0; ACTIVATE_LEN];
    activate[0] = is_click.into();
    activate[8..].copy_from_slice(&u64::from(before).to_le_bytes());
    run(
        session,
        COMPUTER_TRAINING,
        TRAINING_ACTIVATE,
        window.into(),
        &mut Data::Activate(activate),
    )
    .is_none_or(|answer| answer == 0)
}

pub(crate) fn allow_creation(
    session: &Session,
    window: u32,
    creation: Creation,
) -> Option<Creation> {
    let mut data = Data::Create(creation);
    let answer = run(
        session,
        COMPUTER_TRAINING,
        TRAINING_CREATE,
        window.into(),
        &mut data,
    );
    match data {
        Data::Create(creation) if answer.is_none_or(|answer| answer == 0) => Some(creation),
        _ => None,
    }
}
