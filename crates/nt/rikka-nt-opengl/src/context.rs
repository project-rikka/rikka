use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use rikka_nt_graphics::screen;
use rikka_nt_kernel::subsystem::{Width, call_function, can_call_programs};
use rikka_sync::Mutex;

use crate::buffers;
use crate::drawable::{self, Drawable};
use crate::egl::{Object, display, host, token};
use crate::host::table;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Wish {
    pub(crate) api: i32,
    pub(crate) attributes: Vec<i32>,
    pub(crate) shared: u64,
}

impl Default for Wish {
    fn default() -> Self {
        Self {
            api: token::OPENGL_API,
            attributes: Vec::new(),
            shared: 0,
        }
    }
}

#[derive(Debug)]
pub(crate) struct Context {
    wish: Wish,
    group: AtomicU64,
    raw: Mutex<Object>,
}

#[derive(Clone, Debug)]
pub(crate) struct Current {
    context: Arc<Context>,
    pub(crate) draw: Arc<Drawable>,
    read: Arc<Drawable>,
    source: u64,
}

static CONTEXTS: Mutex<Option<HashMap<u64, Arc<Context>>>> = Mutex::new(None);
static IDENTIFY: AtomicU64 = AtomicU64::new(0);

thread_local! {
    static CURRENT: RefCell<Option<Current>> = const { RefCell::new(None) };
    static WISH: RefCell<Option<Wish>> = const { RefCell::new(None) };
    static READ_FROM: Cell<u64> = const { Cell::new(0) };
}

fn find(number: u64) -> Option<Arc<Context>> {
    CONTEXTS.lock().as_ref()?.get(&number).cloned()
}

pub(crate) fn current() -> Option<Current> {
    CURRENT.with_borrow(Clone::clone)
}

pub(crate) fn group() -> u64 {
    CURRENT.with_borrow(|current| {
        current
            .as_ref()
            .map_or(0, |current| current.context.group())
    })
}

pub(crate) fn source() -> u64 {
    CURRENT.with_borrow(|current| current.as_ref().map_or(0, |current| current.source))
}

pub(crate) fn with_wish<T>(wish: Wish, ask: impl FnOnce() -> T) -> T {
    WISH.set(Some(wish));
    let answer = ask();
    WISH.set(None);
    answer
}

pub(crate) fn reading_from<T>(dc: u64, ask: impl FnOnce() -> T) -> T {
    READ_FROM.set(dc);
    let answer = ask();
    READ_FROM.set(0);
    answer
}

impl Wish {
    fn make(&self) -> Option<Object> {
        let shared = find(self.shared).map_or(Object::NONE, |context| *context.raw.lock());
        display()?
            .context(self.api, shared, &self.attributes)
            .inspect_err(|error| tracing::warn!("no context for {self:x?}: {error}"))
            .ok()
    }
}

impl Context {
    fn group(&self) -> u64 {
        self.group.load(Ordering::Acquire)
    }
}

impl Current {
    pub(crate) fn apply(&self) -> bool {
        let Some(display) = display() else {
            return false;
        };
        let context = *self.context.raw.lock();
        let (draw, read) = (self.draw.surface(), self.read.surface());
        display
            .make_current(self.context.wish.api, draw, read, context)
            .inspect_err(|error| tracing::warn!("failed to use context: {error}"))
            .is_ok()
    }
}

pub(crate) fn create(_dc: u64) -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    let wish = WISH.with_borrow_mut(Option::take).unwrap_or_default();
    let Some(raw) = wish.make() else {
        return 0;
    };
    let number = LAST.fetch_add(1, Ordering::Relaxed) + 1;
    let context = Context {
        group: AtomicU64::new(find(wish.shared).map_or(number, |shared| shared.group())),
        wish,
        raw: Mutex::new(raw),
    };
    CONTEXTS
        .lock()
        .get_or_insert_default()
        .insert(number, Arc::new(context));
    number
}

pub(crate) fn create_for_layer(dc: u64, layer: i32) -> u64 {
    if layer == 0 { create(dc) } else { 0 }
}

pub(crate) fn delete(number: u64) -> bool {
    let mut contexts = CONTEXTS.lock();
    let Some(contexts) = contexts.as_mut() else {
        return false;
    };
    let Some(context) = contexts.remove(&number) else {
        return false;
    };
    let group = context.group();
    let is_last = contexts.values().all(|other| other.group() != group);
    if let Some(display) = display() {
        display.destroy_context(*context.raw.lock());
    }
    if is_last {
        buffers::forget_group(group);
    }
    true
}

pub(crate) fn release(_number: u64) -> bool {
    CURRENT.set(None);
    display().is_some_and(|display| {
        display
            .make_current(token::OPENGL_API, Object::NONE, Object::NONE, Object::NONE)
            .is_ok()
    })
}

pub(crate) fn set(dc: u64, number: u64, _set_table: u64) -> u64 {
    let Some(context) = find(number) else {
        return 0;
    };
    let drawable_of = |dc: u64| {
        let window = screen()?.window_of(dc)?;
        drawable::of_window(window)
    };
    let Some(draw) = drawable_of(dc) else {
        tracing::warn!("no pixel format for what a program draws to");
        return 0;
    };
    let source = match READ_FROM.get() {
        0 => dc,
        source => source,
    };
    let read = if source == dc {
        Some(draw.clone())
    } else {
        drawable_of(source)
    };
    let Some(read) = read else {
        return 0;
    };
    draw.follow_window();
    let wanted = Current {
        context,
        draw,
        read,
        source,
    };
    if !wanted.apply() {
        return 0;
    }
    CURRENT.set(Some(wanted));
    table()
}

pub(crate) fn share(first: u64, second: u64) -> bool {
    let (Some(other), Some(second)) = (find(first), find(second)) else {
        return false;
    };
    let wish = Wish {
        shared: first,
        ..second.wish.clone()
    };
    let Some(fresh) = wish.make() else {
        return false;
    };
    second.group.store(other.group(), Ordering::Release);
    let old = std::mem::replace(&mut *second.raw.lock(), fresh);
    if let Some(display) = display() {
        display.destroy_context(old);
    }
    true
}

pub(crate) fn take_callbacks(count: i32, callbacks: u64) {
    const IDENTIFY_AT: i32 = 2;
    if count > IDENTIFY_AT {
        let width = Width::of_process();
        let identify = width.read(width.slot(callbacks, IDENTIFY_AT as usize));
        IDENTIFY.store(identify.unwrap_or_default(), Ordering::Release);
    }
}

pub(crate) fn number_of(context: u64) -> Option<u64> {
    if context == 0 {
        return Some(0);
    }
    let identify = IDENTIFY.load(Ordering::Acquire);
    if identify == 0 {
        return None;
    }
    call_function(identify, &[context])
        .ok()
        .filter(|number| *number != 0)
}

#[derive(Debug)]
struct Listener {
    routine: u64,
    argument: u64,
}

unsafe extern "C" fn hear(
    source: u32,
    kind: u32,
    identifier: u32,
    severity: u32,
    len: i32,
    message: *const i8,
    listener: *const c_void,
) {
    let Some(listener) = (unsafe { listener.cast::<Listener>().as_ref() }) else {
        return;
    };
    if !can_call_programs() {
        return;
    }
    let arguments = [
        source.into(),
        kind.into(),
        identifier.into(),
        severity.into(),
        len as u64,
        message as u64,
        listener.argument,
    ];
    if let Err(status) = call_function(listener.routine, &arguments) {
        tracing::warn!(%status, "failed to tell of message of OpenGL");
    }
}

pub(crate) fn set_listener(routine: u64, argument: u64) {
    let set = host!("glDebugMessageCallback", fn(*const c_void, *const c_void));
    let Some(set) = set else {
        return;
    };
    if routine == 0 {
        unsafe { set(std::ptr::null(), std::ptr::null()) };
        return;
    }
    let listener: &'static Listener = Box::leak(Box::new(Listener { routine, argument }));
    unsafe { set(hear as *const c_void, (&raw const *listener).cast()) };
}
