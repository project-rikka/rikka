use std::collections::VecDeque;
use std::io;
use std::sync::{Arc, OnceLock};
use std::thread;

use rikka_sync::{Jobs, SpawnError, WorkQueue};

const MAX_HELPERS: usize = 4;

const STACK: usize = 512 * 1024;

type Job = Box<dyn FnOnce() + Send>;

static WAITING: WorkQueue<Waiting> = WorkQueue::new(Waiting {
    shared: Vec::new(),
    jobs: VecDeque::new(),
});

pub(crate) trait Shared: Send + Sync {
    fn work_off(&self);
}

pub fn in_background(job: impl FnOnce() + Send + 'static) {
    let job: Job = Box::new(job);
    submit(|waiting| waiting.jobs.push_back(job));
}

pub(crate) fn most_hands() -> usize {
    static MOST: OnceLock<usize> = OnceLock::new();
    *MOST.get_or_init(|| {
        thread::available_parallelism()
            .map(|count| count.get().saturating_sub(1).min(MAX_HELPERS))
            .unwrap_or(0)
    })
}

pub(crate) fn distribute(shared: &Arc<dyn Shared>, hands: usize) {
    let shared = std::iter::repeat_n(Arc::clone(shared), hands);
    submit(|waiting| waiting.shared.extend(shared));
}

pub(crate) fn withdraw(shared: &Arc<dyn Shared>) {
    WAITING.with(|waiting| waiting.shared.retain(|queued| !Arc::ptr_eq(queued, shared)));
}

fn submit(add: impl FnOnce(&mut Waiting)) {
    if let Err(SpawnError { source, stranded }) =
        WAITING.submit(most_hands().max(1), add, spawn_helper)
    {
        tracing::warn!("failed to spawn UI helper thread: {source}");
        stranded.jobs.into_iter().for_each(|job| job());
    }
}

fn spawn_helper() -> io::Result<()> {
    thread::Builder::new()
        .name("rikka-ui-helper".to_owned())
        .stack_size(STACK)
        .spawn(|| {
            WAITING.serve(|work| match work {
                Work::Shared(shared) => shared.work_off(),
                Work::Job(job) => job(),
            });
        })
        .map(drop)
}

#[derive(Default)]
struct Waiting {
    shared: Vec<Arc<dyn Shared>>,
    jobs: VecDeque<Job>,
}

enum Work {
    Shared(Arc<dyn Shared>),
    Job(Job),
}

impl Jobs for Waiting {
    type Job = Work;

    fn waiting(&self) -> usize {
        self.shared.len() + self.jobs.len()
    }

    fn take(&mut self) -> Option<Work> {
        self.shared
            .pop()
            .map(Work::Shared)
            .or_else(|| self.jobs.pop_front().map(Work::Job))
    }
}
