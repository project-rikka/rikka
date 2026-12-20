use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

use crate::error::SendError;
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
}

impl Lifetime {
    pub(crate) fn new(residency: Residency, awaiting: bool) -> Self {
        Self {
            residency,
            awaiting_until: awaiting.then(|| Instant::now() + AWAITED_ACTIVATION),
        }
    }

    pub(crate) fn activated(&mut self) {
        self.awaiting_until = None;
    }

    pub(crate) fn ends(&mut self, windowless: bool, now: Instant) -> bool {
        QUITTING.replace(false) || (windowless && self.ends_windowless(now))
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
