use std::any::Any;
use std::collections::VecDeque;
use std::io;
use std::mem;
use std::panic::{self, AssertUnwindSafe};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;

use rikka_sync::{Condvar, Mutex, WorkQueue};

use crate::Threads;
use crate::nesting::{enter_worker, inside};

const THREAD_NAME: &str = "rikka-parallel";

type Payload = Box<dyn Any + Send>;
type Task<'a> = dyn Fn(usize) + Sync + 'a;

static TICKETS: WorkQueue<VecDeque<Arc<Job>>> = WorkQueue::new(VecDeque::new());

pub(crate) fn join_all(count: usize, task: &Task<'_>) {
    match count {
        0 => {}
        1 => task(0),
        _ => share_out(count, task),
    }
}

fn spawn_helper() -> io::Result<()> {
    thread::Builder::new()
        .name(THREAD_NAME.into())
        .spawn(|| {
            enter_worker();
            TICKETS.serve(|job| job.run_claimed());
        })
        .map(drop)
}

fn share_out(count: usize, task: &Task<'_>) {
    let task = unsafe { mem::transmute::<&Task<'_>, &'static Task<'static>>(task) };
    let job = Arc::new(Job {
        next: AtomicUsize::new(1),
        count,
        task,
        stopped: AtomicBool::new(false),
        progress: Mutex::new(Progress {
            done: 0,
            failure: None,
        }),
        finished: Condvar::new(),
    });
    let helpers = Threads::available().get() - 1;
    let tickets = (0..(count - 1).min(helpers)).map(|_| Arc::clone(&job));
    if let Err(error) = TICKETS.submit(helpers, |queued| queued.extend(tickets), spawn_helper) {
        tracing::warn!("failed to spawn {THREAD_NAME} worker: {}", error.source);
    }
    let completion = Completion(&job);
    inside(|| {
        job.run(0);
        job.run_claimed();
    });
    TICKETS.with(|queued| queued.retain(|queued| !Arc::ptr_eq(queued, &job)));
    drop(completion);
    if let Some(payload) = job.progress.lock().failure.take() {
        panic::resume_unwind(payload);
    }
}

struct Job {
    next: AtomicUsize,
    count: usize,
    task: &'static Task<'static>,
    stopped: AtomicBool,
    progress: Mutex<Progress>,
    finished: Condvar,
}

struct Progress {
    done: usize,
    failure: Option<Payload>,
}

impl Job {
    fn run_claimed(&self) {
        loop {
            let index = self.next.fetch_add(1, Ordering::Relaxed);
            if index >= self.count {
                break;
            }
            self.run(index);
        }
    }

    fn run(&self, index: usize) {
        let failure = if self.stopped.load(Ordering::Relaxed) {
            None
        } else {
            panic::catch_unwind(AssertUnwindSafe(|| (self.task)(index))).err()
        };
        if failure.is_some() {
            self.stopped.store(true, Ordering::Relaxed);
        }
        let mut progress = self.progress.lock();
        if let Some(payload) = failure {
            progress.failure.get_or_insert(payload);
        }
        progress.done += 1;
        if progress.done == self.count {
            self.finished.notify_all();
        }
    }

    fn wait(&self) {
        let mut progress = self.progress.lock();
        while progress.done < self.count {
            progress = self.finished.wait(progress);
        }
    }
}

struct Completion<'a>(&'a Job);

impl Drop for Completion<'_> {
    fn drop(&mut self) {
        self.0.wait();
    }
}
