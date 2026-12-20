use std::collections::{HashMap, VecDeque};
use std::convert::Infallible;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use rikka_file_format::SourceStamp;
use rikka_sync::{Condvar, Mutex};
use rikka_worker::{Stop, Worker};
use video_editor_project::Project;

use crate::cache::{self, Cached, HEARING, SHOTS};
use crate::error::{Error, Result};
use crate::hearing::{Hearing, hear, hear_program};
use crate::shots::{Shots, detect};

const WORKERS: [&str; 2] = [
    "rikka-video-editor-analysis-0",
    "rikka-video-editor-analysis-1",
];
const REMEMBERED: usize = 64;

type Answer<T> = Box<dyn FnOnce(Result<Arc<T>, Arc<Error>>) + Send>;

pub struct Analyses {
    inner: Arc<Inner>,
    _workers: Vec<Worker<Arc<Inner>>>,
}

struct Inner {
    cache: Option<PathBuf>,
    closed: AtomicBool,
    state: Mutex<State>,
    queued: Condvar,
}

#[derive(Default)]
struct State {
    hearings: Memory<Hearing>,
    shots: Memory<Shots>,
    waiting: VecDeque<Job>,
}

struct Memory<T> {
    known: HashMap<PathBuf, Known<T>>,
    tick: u64,
}

enum Known<T> {
    Pending(Vec<Answer<T>>),
    Done {
        stamp: SourceStamp,
        found: Arc<T>,
        used: u64,
    },
}

impl<T> Default for Memory<T> {
    fn default() -> Memory<T> {
        Memory {
            known: HashMap::new(),
            tick: 0,
        }
    }
}

impl<T> Memory<T> {
    fn touch(&mut self) -> u64 {
        self.tick += 1;
        self.tick
    }

    fn remember(&mut self, path: PathBuf, stamp: SourceStamp, found: Arc<T>) {
        let used = self.touch();
        self.known.insert(path, Known::Done { stamp, found, used });
        let done = |known: &Known<T>| matches!(known, Known::Done { .. });
        if self.known.values().filter(|known| done(known)).count() <= REMEMBERED {
            return;
        }
        let oldest = self
            .known
            .iter()
            .filter_map(|(path, known)| match known {
                Known::Done { used, .. } => Some((*used, path)),
                Known::Pending(_) => None,
            })
            .min()
            .map(|(_, path)| path.clone());
        if let Some(oldest) = oldest {
            self.known.remove(&oldest);
        }
    }
}

enum Job {
    Hear(PathBuf),
    Shots(PathBuf, f64),
    Program {
        project: Arc<Project>,
        span: Range<i64>,
        answer: Answer<Hearing>,
    },
}

trait Analysis: Sized + Send + Sync + 'static {
    const CACHED: Cached;

    fn memory(state: &mut State) -> &mut Memory<Self>;

    fn encode(stamp: &SourceStamp, found: &Self) -> Vec<u8>;

    fn decode(stamp: &SourceStamp, bytes: &[u8]) -> Result<Self>;
}

impl Analysis for Hearing {
    const CACHED: Cached = HEARING;

    fn memory(state: &mut State) -> &mut Memory<Hearing> {
        &mut state.hearings
    }

    fn encode(stamp: &SourceStamp, found: &Hearing) -> Vec<u8> {
        cache::encode_hearing(stamp, found)
    }

    fn decode(stamp: &SourceStamp, bytes: &[u8]) -> Result<Hearing> {
        cache::decode_hearing(stamp, bytes)
    }
}

impl Analysis for Shots {
    const CACHED: Cached = SHOTS;

    fn memory(state: &mut State) -> &mut Memory<Shots> {
        &mut state.shots
    }

    fn encode(stamp: &SourceStamp, found: &Shots) -> Vec<u8> {
        cache::encode_shots(stamp, found)
    }

    fn decode(stamp: &SourceStamp, bytes: &[u8]) -> Result<Shots> {
        cache::decode_shots(stamp, bytes)
    }
}

impl Analyses {
    pub fn new(cache: Option<PathBuf>) -> Result<Analyses> {
        let inner = Arc::new(Inner {
            cache,
            closed: AtomicBool::new(false),
            state: Mutex::new(State::default()),
            queued: Condvar::new(),
        });
        let workers = WORKERS
            .into_iter()
            .map(|name| {
                let worker = Arc::clone(&inner);
                Worker::spawn(name, Arc::clone(&inner), move || {
                    Ok::<_, Infallible>(move || worker.work())
                })
            })
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Error::Spawn)?;
        Ok(Analyses {
            inner,
            _workers: workers,
        })
    }

    pub fn hearing(
        &self,
        path: &Path,
        answer: impl FnOnce(Result<Arc<Hearing>, Arc<Error>>) + Send + 'static,
    ) {
        self.inner
            .request(path, Box::new(answer), || Job::Hear(path.to_path_buf()));
    }

    pub fn shots(
        &self,
        path: &Path,
        rate: f64,
        answer: impl FnOnce(Result<Arc<Shots>, Arc<Error>>) + Send + 'static,
    ) {
        self.inner.request(path, Box::new(answer), || {
            Job::Shots(path.to_path_buf(), rate)
        });
    }

    pub fn program(
        &self,
        project: Arc<Project>,
        span: Range<i64>,
        answer: impl FnOnce(Result<Arc<Hearing>, Arc<Error>>) + Send + 'static,
    ) {
        self.inner.queue(Job::Program {
            project,
            span,
            answer: Box::new(answer),
        });
    }

    #[must_use]
    pub fn has_hearing(&self, path: &Path) -> bool {
        self.inner.is_done::<Hearing>(path)
    }

    #[must_use]
    pub fn has_shots(&self, path: &Path) -> bool {
        self.inner.is_done::<Shots>(path)
    }
}

impl std::fmt::Debug for Analyses {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Analyses")
            .field("cache", &self.inner.cache)
            .finish_non_exhaustive()
    }
}

impl Stop for Inner {
    fn stop(&self) {
        self.closed.store(true, Ordering::Release);
        let _state = self.state.lock();
        self.queued.notify_all();
    }
}

impl Inner {
    fn request<T: Analysis>(&self, path: &Path, answer: Answer<T>, job: impl FnOnce() -> Job) {
        let fresh = cache::stamp(path);
        let mut state = self.state.lock();
        let memory = T::memory(&mut state);
        let tick = memory.touch();
        match (memory.known.get_mut(path), &fresh) {
            (Some(Known::Pending(answers)), _) => {
                answers.push(answer);
                return;
            }
            (Some(Known::Done { stamp, found, used }), Ok(now)) if stamp == now => {
                *used = tick;
                let found = Arc::clone(found);
                drop(state);
                answer(Ok(found));
                return;
            }
            _ => {}
        }
        let known = &mut memory.known;
        if let Err(error) = fresh {
            known.remove(path);
            drop(state);
            answer(Err(Arc::new(error)));
            return;
        }
        known.insert(path.to_path_buf(), Known::Pending(vec![answer]));
        state.waiting.push_back(job());
        drop(state);
        self.queued.notify_one();
    }

    fn queue(&self, job: Job) {
        self.state.lock().waiting.push_back(job);
        self.queued.notify_one();
    }

    fn is_done<T: Analysis>(&self, path: &Path) -> bool {
        let Ok(now) = cache::stamp(path) else {
            return false;
        };
        let mut state = self.state.lock();
        matches!(
            T::memory(&mut state).known.get(path),
            Some(Known::Done { stamp, .. }) if *stamp == now
        )
    }

    fn work(&self) {
        while let Some(job) = self.next() {
            let stopped = || self.closed.load(Ordering::Acquire);
            match job {
                Job::Hear(path) => self.settle(&path, |path| hear(path, &stopped)),
                Job::Shots(path, rate) => self.settle(&path, |path| detect(path, rate, &stopped)),
                Job::Program {
                    project,
                    span,
                    answer,
                } => answer(
                    hear_program(project, span, &stopped)
                        .map(Arc::new)
                        .map_err(Arc::new),
                ),
            }
        }
    }

    fn next(&self) -> Option<Job> {
        let mut state = self.state.lock();
        loop {
            if self.closed.load(Ordering::Acquire) {
                return None;
            }
            if let Some(job) = state.waiting.pop_front() {
                return Some(job);
            }
            state = self.queued.wait(state);
        }
    }

    fn settle<T: Analysis>(&self, path: &Path, analyse: impl FnOnce(&Path) -> Result<T>) {
        let result = cache::stamp(path).and_then(|stamp| {
            let found = self.cached::<T>(&stamp).map_or_else(
                || -> Result<T> {
                    let found = analyse(path)?;
                    self.store(&stamp, &found);
                    Ok(found)
                },
                Ok,
            )?;
            Ok((stamp, Arc::new(found)))
        });
        let mut state = self.state.lock();
        let memory = T::memory(&mut state);
        let answers = match memory.known.remove(path) {
            Some(Known::Pending(answers)) => answers,
            Some(Known::Done { .. }) | None => Vec::new(),
        };
        let result = match result {
            Ok((stamp, found)) => {
                memory.remember(path.to_path_buf(), stamp, Arc::clone(&found));
                Ok(found)
            }
            Err(error) => Err(Arc::new(error)),
        };
        drop(state);
        for answer in answers {
            answer(result.clone());
        }
    }

    fn cached<T: Analysis>(&self, stamp: &SourceStamp) -> Option<T> {
        let file = T::CACHED.file(self.cache.as_deref()?, stamp);
        let bytes = std::fs::read(&file).ok()?;
        T::decode(stamp, &bytes)
            .inspect_err(|error| {
                tracing::debug!(%error, path = %file.display(), "discarding analysis cache");
            })
            .ok()
    }

    fn store<T: Analysis>(&self, stamp: &SourceStamp, found: &T) {
        let Some(folder) = self.cache.as_deref() else {
            return;
        };
        let file = T::CACHED.file(folder, stamp);
        let written = std::fs::create_dir_all(folder)
            .and_then(|()| rikka_fs::replace(&file, T::encode(stamp, found)));
        if let Err(error) = written {
            tracing::debug!(%error, path = %file.display(), "failed to write analysis cache");
        }
    }
}
