use rikka_sync::{Condvar, Mutex, MutexGuard};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::task::{Poll, Waker};

use futures_util::Stream;

use crate::address::Address;
use crate::error::Error;
use crate::item::Item;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Task<L: Address> {
    Copy { sources: Vec<L>, into: L },
    Move { sources: Vec<L>, into: L },
    Relocate { placements: Vec<Placement<L>> },
    Trash { items: Vec<L> },
    Delete { items: Vec<L> },
    Restore { items: Vec<L> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskKind {
    Copy,
    Move,
    Trash,
    Delete,
    Restore,
    Compress,
    Extract,
    Convert,
}

impl<L: Address> Task<L> {
    #[must_use]
    pub fn kind(&self) -> TaskKind {
        match self {
            Self::Copy { .. } => TaskKind::Copy,
            Self::Move { .. } | Self::Relocate { .. } => TaskKind::Move,
            Self::Trash { .. } => TaskKind::Trash,
            Self::Delete { .. } => TaskKind::Delete,
            Self::Restore { .. } => TaskKind::Restore,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placement<L: Address> {
    pub from: L,
    pub to: L,
}

impl<L: Address> Placement<L> {
    #[must_use]
    pub fn new(from: L, to: L) -> Self {
        Self { from, to }
    }

    #[must_use]
    pub fn reversed(&self) -> Self {
        Self {
            from: self.to.clone(),
            to: self.from.clone(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Preparing,
    Working,
    Asking,
    Done,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub phase: Phase,
    pub items_total: u64,
    pub items_done: u64,
    pub bytes_total: u64,
    pub bytes_done: u64,
}

impl Progress {
    #[must_use]
    pub fn fraction(&self) -> Option<f32> {
        if self.phase == Phase::Preparing {
            return None;
        }
        if self.bytes_total > 0 {
            return Some(self.bytes_done as f32 / self.bytes_total as f32);
        }
        (self.items_total > 0).then_some(self.items_done as f32 / self.items_total as f32)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Conflict<I: Item> {
    pub source: I,
    pub existing: I,
    pub destination: I::Location,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Denial<L: Address> {
    pub at: L,
    pub permanent: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Question<I: Item> {
    Conflict(Conflict<I>),
    Denied(Denial<I::Location>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resolution {
    Replace,
    Keep,
    Skip,
    Elevate,
    Cancel,
}

#[derive(Clone, Debug)]
pub struct Snapshot<I: Item> {
    pub progress: Progress,
    pub question: Option<Question<I>>,
    pub outcome: Option<Outcome<I::Location>>,
}

#[derive(Clone, Debug)]
pub struct Outcome<L: Address> {
    pub cancelled: bool,
    pub failures: Vec<Failure<L>>,
    pub placed: Vec<Placement<L>>,
}

impl<L: Address> Default for Outcome<L> {
    fn default() -> Self {
        Self {
            cancelled: false,
            failures: Vec::new(),
            placed: Vec::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Failure<L: Address> {
    pub at: L,
    pub error: Error<L>,
}

impl<L: Address> Failure<L> {
    #[must_use]
    pub fn new(at: L, error: Error<L>) -> Self {
        Self { at, error }
    }
}

pub(crate) struct Shared<I: Item> {
    inner: Mutex<Inner<I>>,
    answered: Condvar,
    changed: Condvar,
    cancelled: AtomicBool,
    revision: AtomicU64,
    wakers: Mutex<Vec<Waker>>,
}

impl<I: Item> Default for Shared<I> {
    fn default() -> Self {
        Self {
            inner: Mutex::new(Inner::default()),
            answered: Condvar::default(),
            changed: Condvar::default(),
            cancelled: AtomicBool::default(),
            revision: AtomicU64::default(),
            wakers: Mutex::default(),
        }
    }
}

impl<I: Item> Shared<I> {
    pub(crate) fn lock(&self) -> MutexGuard<'_, Inner<I>> {
        self.inner.lock()
    }

    pub(crate) fn update(&self, change: impl FnOnce(&mut Inner<I>)) {
        change(&mut self.lock());
        self.revision.fetch_add(1, Ordering::Release);
        self.changed.notify_all();
        let wakers = std::mem::take(&mut *self.wakers.lock());
        for waker in wakers {
            waker.wake();
        }
    }

    pub(crate) fn ask(&self, question: Question<I>) -> Resolution {
        let topic = Topic::of(&question);
        if let Some(standing) = self.lock().standing(topic) {
            return standing;
        }
        self.update(|inner| {
            inner.progress.phase = Phase::Asking;
            inner.question = Some(question);
            inner.answer = None;
        });
        let answer = {
            let mut inner = self.lock();
            loop {
                if let Some(answer) = inner.answer.take() {
                    break answer;
                }
                inner = self.answered.wait(inner);
            }
        };
        self.update(|inner| {
            inner.question = None;
            inner.progress.phase = Phase::Working;
        });
        answer
    }

    pub(crate) fn stand(&self, topic: Topic, resolution: Resolution) {
        self.lock().stand(topic, resolution);
    }

    pub(crate) fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }

    fn register(&self, waker: &Waker) {
        let mut wakers = self.wakers.lock();
        if !wakers.iter().any(|known| known.will_wake(waker)) {
            wakers.push(waker.clone());
        }
    }
}

impl<I: Item> std::fmt::Debug for Shared<I> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Shared")
            .field("inner", &*self.lock())
            .field("cancelled", &self.is_cancelled())
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Topic {
    Conflict,
    Denial,
}

impl Topic {
    fn of<I: Item>(question: &Question<I>) -> Self {
        match question {
            Question::Conflict(_) => Self::Conflict,
            Question::Denied(_) => Self::Denial,
        }
    }
}

#[derive(Debug)]
pub(crate) struct Inner<I: Item> {
    pub(crate) progress: Progress,
    pub(crate) question: Option<Question<I>>,
    pub(crate) answer: Option<Resolution>,
    standing_conflict: Option<Resolution>,
    standing_denial: Option<Resolution>,
    pub(crate) outcome: Option<Outcome<I::Location>>,
}

impl<I: Item> Default for Inner<I> {
    fn default() -> Self {
        Self {
            progress: Progress::default(),
            question: None,
            answer: None,
            standing_conflict: None,
            standing_denial: None,
            outcome: None,
        }
    }
}

impl<I: Item> Inner<I> {
    fn standing(&self, topic: Topic) -> Option<Resolution> {
        match topic {
            Topic::Conflict => self.standing_conflict,
            Topic::Denial => self.standing_denial,
        }
    }

    fn stand(&mut self, topic: Topic, resolution: Resolution) {
        match topic {
            Topic::Conflict => self.standing_conflict = Some(resolution),
            Topic::Denial => self.standing_denial = Some(resolution),
        }
    }

    fn remember(&mut self, resolution: Resolution) {
        match resolution {
            Resolution::Replace | Resolution::Keep => self.stand(Topic::Conflict, resolution),
            Resolution::Elevate => self.stand(Topic::Denial, resolution),
            Resolution::Skip => {
                let topic = self.question.as_ref().map_or(Topic::Conflict, Topic::of);
                self.stand(topic, resolution);
            }
            Resolution::Cancel => {
                self.stand(Topic::Conflict, resolution);
                self.stand(Topic::Denial, resolution);
            }
        }
    }

    fn snapshot(&self) -> Snapshot<I> {
        Snapshot {
            progress: self.progress.clone(),
            question: self.question.clone(),
            outcome: self.outcome.clone(),
        }
    }
}

#[derive(Debug)]
pub struct Operation<I: Item> {
    shared: Arc<Shared<I>>,
    kind: TaskKind,
}

impl<I: Item> Operation<I> {
    pub(crate) fn new(shared: Arc<Shared<I>>, kind: TaskKind) -> Self {
        Self { shared, kind }
    }

    #[must_use]
    pub fn kind(&self) -> TaskKind {
        self.kind
    }

    #[must_use]
    pub fn snapshot(&self) -> Snapshot<I> {
        self.shared.lock().snapshot()
    }

    #[must_use]
    pub fn is_finished(&self) -> bool {
        self.shared.lock().outcome.is_some()
    }

    pub fn updates(&self) -> impl Stream<Item = Snapshot<I>> + Send + 'static + use<I> {
        let shared = Arc::clone(&self.shared);
        let mut delivered = None;
        let mut finished = false;
        futures_util::stream::poll_fn(move |context| {
            if finished {
                return Poll::Ready(None);
            }
            shared.register(context.waker());
            let revision = shared.revision.load(Ordering::Acquire);
            if delivered == Some(revision) {
                return Poll::Pending;
            }
            delivered = Some(revision);
            let snapshot = shared.lock().snapshot();
            finished = snapshot.outcome.is_some();
            Poll::Ready(Some(snapshot))
        })
    }

    #[must_use]
    pub fn wait_until(&self, mut reached: impl FnMut(&Snapshot<I>) -> bool) -> Snapshot<I> {
        let mut inner = self.shared.lock();
        loop {
            let snapshot = inner.snapshot();
            if snapshot.outcome.is_some() || reached(&snapshot) {
                return snapshot;
            }
            inner = self.shared.changed.wait(inner);
        }
    }

    pub fn wait(&self) -> Outcome<I::Location> {
        let mut inner = self.shared.lock();
        loop {
            if let Some(outcome) = &inner.outcome {
                return outcome.clone();
            }
            inner = self.shared.changed.wait(inner);
        }
    }

    pub fn resolve(&self, resolution: Resolution, remember: bool) {
        {
            let mut inner = self.shared.lock();
            inner.answer = Some(resolution);
            if remember {
                inner.remember(resolution);
            }
        }
        self.shared.answered.notify_all();
    }

    pub fn cancel(&self) {
        self.shared.cancelled.store(true, Ordering::Relaxed);
        self.resolve(Resolution::Cancel, true);
    }
}

impl<I: Item> Drop for Operation<I> {
    fn drop(&mut self) {
        if !self.is_finished() {
            self.cancel();
        }
    }
}
