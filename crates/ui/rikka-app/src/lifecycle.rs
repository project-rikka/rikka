use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

use crate::error::{Error, Result, SendError};
use crate::tasks::{LoopEvent, LoopProxy};

const AWAITED_ACTIVATION: Duration = Duration::from_secs(25);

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

pub(crate) fn install(proxy: &LoopProxy) {
    DISPATCHER.set(Some(Dispatcher(proxy.clone())));
}

pub(crate) fn uninstall() {
    DISPATCHER.set(None);
}

#[derive(Debug)]
pub(crate) struct Lifetime {
    residency: Residency,
    awaiting_until: Option<Instant>,
    ended: bool,
    error: Option<Error>,
}

impl Lifetime {
    pub(crate) fn new(residency: Residency, awaiting: bool) -> Self {
        Self {
            residency,
            awaiting_until: awaiting.then(|| Instant::now() + AWAITED_ACTIVATION),
            ended: false,
            error: None,
        }
    }

    pub(crate) fn activated(&mut self) {
        self.awaiting_until = None;
    }

    pub(crate) fn settle(&mut self, windowless: bool, now: Instant) {
        if QUITTING.replace(false) || (windowless && self.ends_windowless(now)) {
            self.ended = true;
        }
    }

    pub(crate) fn fail(&mut self, error: Error) {
        tracing::error!("fatal error: {error}");
        self.error.get_or_insert(error);
        self.ended = true;
    }

    pub(crate) fn has_ended(&self) -> bool {
        self.ended
    }

    pub(crate) fn outcome(&mut self) -> Result<()> {
        self.error.take().map_or(Ok(()), Err)
    }

    fn ends_windowless(&mut self, now: Instant) -> bool {
        if let Some(until) = self.awaiting_until {
            if now < until {
                return false;
            }
            self.awaiting_until = None;
        }
        self.residency == Residency::WhileWindowsOpen
    }

    pub(crate) fn deadline(&self) -> Option<Instant> {
        self.awaiting_until
    }
}
