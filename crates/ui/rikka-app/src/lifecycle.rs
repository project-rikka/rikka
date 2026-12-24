use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::error::{Error, Result, SendError};
use crate::tasks::{LoopEvent, LoopProxy};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Residency {
    #[default]
    WhileWindowsOpen,
    UntilQuit,
}

#[derive(Clone)]
pub struct Dispatcher(LoopProxy);

impl Dispatcher {
    pub fn send(&self, work: impl FnOnce() + Send + 'static) -> Result<(), SendError> {
        self.0
            .send_event(LoopEvent::Run(Box::new(work)))
            .map_err(|_| SendError)
    }
}

impl std::fmt::Debug for Dispatcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Dispatcher").finish_non_exhaustive()
    }
}

static INTERRUPTED: AtomicBool = AtomicBool::new(false);

thread_local! {
    static DISPATCHER: RefCell<Option<Dispatcher>> = const { RefCell::new(None) };
    static QUITTING: Cell<bool> = const { Cell::new(false) };
}

#[must_use]
pub fn dispatcher() -> Option<Dispatcher> {
    DISPATCHER.with_borrow(Clone::clone)
}

pub fn quit() {
    QUITTING.set(true);
}

/// Whether the app ends although the person closed neither its windows nor the app: its session
/// went away, or the process was asked to end. Windows that are dropped then leave what they keep
/// for the next start.
#[must_use]
pub fn is_interrupted() -> bool {
    INTERRUPTED.load(Ordering::Acquire)
}

pub(crate) fn install(proxy: &LoopProxy) {
    DISPATCHER.set(Some(Dispatcher(proxy.clone())));
}

pub(crate) fn uninstall() {
    DISPATCHER.set(None);
}

#[derive(Debug)]
pub(crate) struct Lifetime {
    residency: Residency,
    ended: bool,
    error: Option<Error>,
}

impl Lifetime {
    pub(crate) fn new(residency: Residency) -> Self {
        Self {
            residency,
            ended: false,
            error: None,
        }
    }

    pub(crate) fn settle(&mut self, windowless: bool) {
        let ends_windowless = windowless && self.residency == Residency::WhileWindowsOpen;
        if QUITTING.replace(false) || ends_windowless {
            self.ended = true;
        }
    }

    pub(crate) fn fail(&mut self, error: Error) {
        tracing::error!("fatal error: {error}");
        self.error.get_or_insert(error);
        self.interrupt();
    }

    pub(crate) fn interrupt(&mut self) {
        INTERRUPTED.store(true, Ordering::Release);
        self.ended = true;
    }

    pub(crate) fn has_ended(&self) -> bool {
        self.ended
    }

    pub(crate) fn outcome(&mut self) -> Result<()> {
        self.error.take().map_or(Ok(()), Err)
    }
}
