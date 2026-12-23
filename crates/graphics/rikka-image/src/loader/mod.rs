mod handle;
mod request;
mod task;

use std::collections::VecDeque;
use std::io;
use std::sync::Arc;
use std::sync::mpsc::{SyncSender, sync_channel};
use std::thread::JoinHandle;

use rikka_sync::{Mutex, SpawnError, WorkQueue};
use rikka_types::Source;

pub use handle::LoadHandle;
pub use request::LoadRequest;

use crate::budget::{Budget, Reservation};
use crate::error::Error;
use handle::{Decoded, JobState};
use task::Task;

const MAX_DEFAULT_THREADS: usize = 8;

#[derive(Debug)]
pub struct ImageLoader {
    queue: Arc<WorkQueue<VecDeque<Job>>>,
    workers: Mutex<Vec<JoinHandle<()>>>,
    limit: usize,
    budget: Budget,
    notice: Option<Notice>,
}

#[derive(Clone)]
struct Notice(Arc<dyn Fn() + Send + Sync>);

impl std::fmt::Debug for Notice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Notice").finish_non_exhaustive()
    }
}

impl ImageLoader {
    #[must_use]
    pub fn new() -> ImageLoader {
        let cores = std::thread::available_parallelism().map_or(1, |cores| cores.get());
        ImageLoader::with_threads((cores - 1).clamp(1, MAX_DEFAULT_THREADS))
    }

    #[must_use]
    pub fn with_threads(threads: usize) -> ImageLoader {
        ImageLoader {
            queue: Arc::default(),
            workers: Mutex::new(Vec::new()),
            limit: threads.max(1),
            budget: Budget::default(),
            notice: None,
        }
    }

    #[must_use]
    pub fn with_budget(mut self, budget: Budget) -> ImageLoader {
        self.budget = budget;
        self
    }

    #[must_use]
    pub fn notifying(mut self, notice: impl Fn() + Send + Sync + 'static) -> ImageLoader {
        self.notice = Some(Notice(Arc::new(notice)));
        self
    }

    #[must_use]
    pub fn budget(&self) -> &Budget {
        &self.budget
    }

    fn spawn_worker(&self) -> io::Result<()> {
        let queue = Arc::clone(&self.queue);
        let worker = std::thread::Builder::new()
            .name("rikka-image".to_owned())
            .spawn(move || queue.serve(Job::run))?;
        let mut workers = self.workers.lock();
        workers.retain(|worker| !worker.is_finished());
        workers.push(worker);
        Ok(())
    }

    pub fn read<'a>(&self, source: impl Into<Source<'a>>) -> LoadRequest<'_> {
        LoadRequest::new(self, source.into().into_owned())
    }

    pub fn load<'a>(&self, source: impl Into<Source<'a>>) -> LoadHandle {
        self.read(source).submit()
    }

    #[must_use]
    pub fn pending(&self) -> usize {
        self.queue.with(|jobs| jobs.len())
    }

    #[must_use]
    pub fn threads(&self) -> usize {
        self.queue.threads()
    }
}

impl Default for ImageLoader {
    fn default() -> ImageLoader {
        ImageLoader::new()
    }
}

impl Drop for ImageLoader {
    fn drop(&mut self) {
        self.queue.close();
        self.budget.close();
        for worker in self.workers.get_mut().drain(..) {
            if worker.join().is_err() {
                tracing::error!("image loader worker panicked");
            }
        }
    }
}

fn submit(loader: &ImageLoader, task: Task) -> LoadHandle {
    let state = Arc::new(JobState::default());
    let (sender, receiver) = sync_channel(1);

    let job = Job {
        task,
        delivery: Delivery {
            state: Arc::clone(&state),
            result: sender,
            budget: loader.budget.clone(),
            notice: loader.notice.clone(),
        },
    };
    let submitted = loader.queue.submit(
        loader.limit,
        |jobs| jobs.push_back(job),
        || loader.spawn_worker(),
    );
    if let Err(SpawnError { source, stranded }) = submitted {
        tracing::warn!("failed to spawn image loader thread: {source}");
        for job in stranded {
            job.fail(io::Error::new(source.kind(), source.to_string()));
        }
    }

    LoadHandle::new(receiver, state)
}

#[derive(Debug)]
struct Job {
    task: Task,
    delivery: Delivery,
}

impl Job {
    fn run(self) {
        let Job { task, delivery } = self;
        if delivery.state.is_cancelled() {
            return;
        }
        if let Some(decoded) = task.run(&delivery.budget, &delivery.state) {
            delivery.result.send(decoded).ok();
        }
    }

    fn fail(self, error: io::Error) {
        self.delivery
            .result
            .send(Decoded {
                image: Err(Error::Io(error)),
                follows_scheme: false,
                reservation: Reservation::empty(),
            })
            .ok();
    }
}

#[derive(Debug)]
struct Delivery {
    state: Arc<JobState>,
    result: SyncSender<Decoded>,
    budget: Budget,
    notice: Option<Notice>,
}

impl Drop for Delivery {
    fn drop(&mut self) {
        self.state.finish();
        if let Some(Notice(notice)) = &self.notice {
            notice();
        }
    }
}
