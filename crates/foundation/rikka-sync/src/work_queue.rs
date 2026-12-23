use std::collections::VecDeque;
use std::fmt;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::MutexGuard;
use std::time::{Duration, Instant};

use crate::{Condvar, Mutex};

/// How long a thread serving a [`WorkQueue`] stays without finding a job.
///
/// An idle thread holds its stack, its thread-local caches and the heap pages it allocated from.
pub const IDLE_TIMEOUT: Duration = Duration::from_secs(10);

/// The jobs waiting in a [`WorkQueue`], which decide what a thread runs next.
pub trait Jobs: Default {
    type Job;

    /// How many threads the waiting jobs could keep busy.
    fn waiting(&self) -> usize;

    fn take(&mut self) -> Option<Self::Job>;
}

impl<T> Jobs for VecDeque<T> {
    type Job = T;

    fn waiting(&self) -> usize {
        self.len()
    }

    fn take(&mut self) -> Option<T> {
        self.pop_front()
    }
}

/// The queue of a thread pool that starts threads for waiting jobs and lets idle ones end.
///
/// [`submit`](Self::submit) starts threads through the pool's own `spawn`, and each of them calls
/// [`serve`](Self::serve). The queue counts them under the lock of the jobs, so no job is left to
/// a thread that is just ending.
#[derive(Default)]
pub struct WorkQueue<J> {
    state: Mutex<State<J>>,
    ready: Condvar,
}

#[derive(Default)]
struct State<J> {
    jobs: J,
    starting: usize,
    running: usize,
    idle: usize,
    closed: bool,
}

/// A thread for the queue could not be started.
pub struct SpawnError<J> {
    pub source: io::Error,
    /// The jobs taken back from the queue because no thread is left to run them.
    pub stranded: J,
}

impl<J: Jobs> WorkQueue<J> {
    pub const fn new(jobs: J) -> Self {
        Self {
            state: Mutex::new(State {
                jobs,
                starting: 0,
                running: 0,
                idle: 0,
                closed: false,
            }),
            ready: Condvar::new(),
        }
    }

    /// Reads or changes the waiting jobs; new ones go through [`submit`](Self::submit).
    pub fn with<R>(&self, access: impl FnOnce(&mut J) -> R) -> R {
        access(&mut self.state.lock().jobs)
    }

    /// The threads that serve the queue or are about to.
    pub fn threads(&self) -> usize {
        self.state.lock().threads()
    }

    /// Adds jobs with `add`, then wakes idle threads and calls `spawn` for each missing one, so
    /// that at most `most` threads exist.
    pub fn submit(
        &self,
        most: usize,
        add: impl FnOnce(&mut J),
        mut spawn: impl FnMut() -> io::Result<()>,
    ) -> Result<(), SpawnError<J>> {
        let missing = {
            let mut state = self.state.lock();
            add(&mut state.jobs);
            let waiting = state.jobs.waiting();
            for _ in 0..waiting.min(state.idle) {
                self.ready.notify_one();
            }
            let missing = waiting
                .saturating_sub(state.idle + state.starting)
                .min(most.saturating_sub(state.threads()));
            state.starting += missing;
            missing
        };
        for started in 0..missing {
            if let Err(source) = spawn() {
                let mut state = self.state.lock();
                state.starting -= missing - started;
                return Err(SpawnError {
                    source,
                    stranded: match state.threads() {
                        0 => std::mem::take(&mut state.jobs),
                        _ => J::default(),
                    },
                });
            }
        }
        Ok(())
    }

    /// Runs jobs on this thread until none came for [`IDLE_TIMEOUT`] or the queue is closed.
    ///
    /// A job that panics ends alone, and the thread goes on with the next one.
    pub fn serve(&self, mut run: impl FnMut(J::Job)) {
        {
            let mut state = self.state.lock();
            state.starting -= 1;
            state.running += 1;
        }
        while let Some(job) = self.next() {
            let _ = catch_unwind(AssertUnwindSafe(|| run(job)));
        }
    }

    fn next(&self) -> Option<J::Job> {
        let deadline = Instant::now() + IDLE_TIMEOUT;
        let mut state = self.state.lock();
        loop {
            if let Some(job) = state.jobs.take() {
                return Some(job);
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if state.closed || left.is_zero() {
                state.running -= 1;
                return None;
            }
            state = self.wait(state, left);
        }
    }

    fn wait<'a>(
        &self,
        mut state: MutexGuard<'a, State<J>>,
        left: Duration,
    ) -> MutexGuard<'a, State<J>> {
        state.idle += 1;
        let (mut state, _) = self.ready.wait_timeout(state, left);
        state.idle -= 1;
        state
    }

    /// Ends every serving thread once the waiting jobs are done.
    pub fn close(&self) {
        self.state.lock().closed = true;
        self.ready.notify_all();
    }
}

impl<J> State<J> {
    fn threads(&self) -> usize {
        self.starting + self.running
    }
}

impl<J> fmt::Debug for SpawnError<J> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SpawnError")
            .field("source", &self.source)
            .finish_non_exhaustive()
    }
}

impl<J> fmt::Debug for WorkQueue<J> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let state = self.state.lock();
        formatter
            .debug_struct("WorkQueue")
            .field("threads", &state.threads())
            .field("idle", &state.idle)
            .finish_non_exhaustive()
    }
}
