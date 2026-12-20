use std::any::Any;
use std::collections::VecDeque;
use std::mem;
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread;

use rikka_sync::{Condvar, Mutex};

use crate::Threads;
use crate::nesting::{enter_worker, inside};

const THREAD_NAME: &str = "rikka-parallel";

type Payload = Box<dyn Any + Send>;
type Task<'a> = dyn Fn(usize) + Sync + 'a;

pub(crate) fn join_all(count: usize, task: &Task<'_>) {
    match count {
        0 => {}
        1 => task(0),
        _ => Pool::get().join_all(count, task),
    }
}

struct Pool {
    queue: Mutex<VecDeque<Arc<Job>>>,
    ready: Condvar,
    helpers: usize,
}

impl Pool {
    fn get() -> &'static Pool {
        static POOL: OnceLock<&'static Pool> = OnceLock::new();
        POOL.get_or_init(|| {
            let pool: &'static Pool = Box::leak(Box::new(Pool {
                queue: Mutex::new(VecDeque::new()),
                ready: Condvar::new(),
                helpers: Threads::available().get() - 1,
            }));
            for _ in 0..pool.helpers {
                let spawned = thread::Builder::new()
                    .name(THREAD_NAME.into())
                    .spawn(move || pool.serve());
                if let Err(error) = spawned {
                    tracing::warn!("failed to spawn {THREAD_NAME} worker: {error}");
                    break;
                }
            }
            pool
        })
    }

    fn join_all(&self, count: usize, task: &Task<'_>) {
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
        let tickets = (count - 1).min(self.helpers);
        self.queue
            .lock()
            .extend((0..tickets).map(|_| Arc::clone(&job)));
        for _ in 0..tickets {
            self.ready.notify_one();
        }
        let completion = Completion(&job);
        inside(|| {
            job.run(0);
            job.run_claimed();
        });
        self.queue
            .lock()
            .retain(|queued| !Arc::ptr_eq(queued, &job));
        drop(completion);
        if let Some(payload) = job.progress.lock().failure.take() {
            panic::resume_unwind(payload);
        }
    }

    fn serve(&'static self) {
        enter_worker();
        loop {
            let job = {
                let mut queue = self.queue.lock();
                loop {
                    if let Some(job) = queue.pop_front() {
                        break job;
                    }
                    queue = self.ready.wait(queue);
                }
            };
            job.run_claimed();
        }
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
