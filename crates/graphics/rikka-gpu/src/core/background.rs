use std::collections::VecDeque;
use std::sync::OnceLock;

use rikka_sync::{Condvar, Mutex, WorkQueue};

use crate::core::exit;

type Job = Box<dyn FnOnce() + Send>;

pub(crate) struct Pool {
    name: &'static str,
    workers: fn() -> usize,
    most: OnceLock<usize>,
    queue: WorkQueue<VecDeque<Job>>,
}

impl Pool {
    pub(crate) const fn new(name: &'static str, workers: fn() -> usize) -> Self {
        Self {
            name,
            workers,
            most: OnceLock::new(),
            queue: WorkQueue::new(VecDeque::new()),
        }
    }

    pub(crate) fn enqueue(&'static self, job: impl FnOnce() + Send + 'static) {
        let most = *self.most.get_or_init(|| {
            exit::hold();
            (self.workers)()
        });
        let spawn = || {
            std::thread::Builder::new()
                .name(self.name.to_owned())
                .spawn(|| self.queue.serve(exit::run))
                .map(drop)
        };
        let job: Job = Box::new(job);
        if let Err(error) = self.queue.submit(most, |jobs| jobs.push_back(job), spawn) {
            tracing::warn!("failed to start a {} thread: {}", self.name, error.source);
            error.stranded.into_iter().for_each(|job| job());
        }
    }
}

enum Stage<T> {
    Queued,
    Running,
    Done(T),
    Taken,
}

pub(crate) struct Slot<T> {
    stage: Mutex<Stage<T>>,
    settled: Condvar,
}

impl<T> Slot<T> {
    pub(crate) fn queued() -> Self {
        Self {
            stage: Mutex::new(Stage::Queued),
            settled: Condvar::new(),
        }
    }

    pub(crate) fn run(&self, work: impl FnOnce() -> T) -> bool {
        {
            let mut stage = self.stage.lock();
            if !matches!(*stage, Stage::Queued) {
                return false;
            }
            *stage = Stage::Running;
        }
        let value = work();
        *self.stage.lock() = Stage::Done(value);
        self.settled.notify_all();
        true
    }

    pub(crate) fn is_done(&self) -> bool {
        matches!(*self.stage.lock(), Stage::Done(_))
    }

    pub(crate) fn unless_done(&self, pending: impl FnOnce()) {
        let stage = self.stage.lock();
        if !matches!(*stage, Stage::Done(_)) {
            pending();
        }
    }

    pub(crate) fn take(&self) -> Option<T> {
        let mut stage = self.stage.lock();
        match &*stage {
            Stage::Done(_) => Self::taken(&mut stage),
            Stage::Queued | Stage::Running | Stage::Taken => None,
        }
    }

    pub(crate) fn claim(&self) -> Option<T> {
        let mut stage = self
            .settled
            .wait_while(self.stage.lock(), |stage| matches!(stage, Stage::Running));
        Self::taken(&mut stage)
    }

    fn taken(stage: &mut Stage<T>) -> Option<T> {
        match std::mem::replace(stage, Stage::Taken) {
            Stage::Done(value) => Some(value),
            Stage::Queued | Stage::Running | Stage::Taken => None,
        }
    }
}
