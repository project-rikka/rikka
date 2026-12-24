use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

#[derive(Clone, Debug, Default)]
pub(crate) struct Activity(Arc<State>);

#[derive(Debug, Default)]
struct State {
    asking: AtomicUsize,
    running: AtomicBool,
}

impl Activity {
    pub(crate) fn ask(&self) -> Asking {
        self.0.asking.fetch_add(1, Ordering::AcqRel);
        Asking(self.clone())
    }

    pub(crate) fn try_run(&self) -> Option<Running> {
        self.0
            .running
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| Running(self.clone()))
    }

    pub(crate) fn is_running(&self) -> bool {
        self.0.running.load(Ordering::Acquire)
    }

    pub(crate) fn is_idle(&self) -> bool {
        self.0.asking.load(Ordering::Acquire) == 0 && !self.is_running()
    }
}

#[derive(Debug)]
pub(crate) struct Asking(Activity);

impl Drop for Asking {
    fn drop(&mut self) {
        self.0.0.asking.fetch_sub(1, Ordering::AcqRel);
    }
}

#[derive(Debug)]
pub(crate) struct Running(Activity);

impl Drop for Running {
    fn drop(&mut self) {
        self.0.0.running.store(false, Ordering::Release);
    }
}
