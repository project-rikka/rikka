use std::collections::{BTreeSet, HashMap, VecDeque};
use std::convert::Infallible;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use rikka_audio_decode::Sound;
use rikka_resample::ResampleQuality;
use rikka_sync::{Condvar, Mutex};
use rikka_worker::{Stop, Worker};

use crate::error::{Error, Result};
use crate::mixer::MIX_RATE;

const DECODER: &str = "rikka-animator-media";
const RESAMPLING: ResampleQuality = ResampleQuality::High;

#[derive(Debug)]
pub struct Media {
    sound: Sound,
}

impl Media {
    pub fn decode(path: &Path) -> Result<Media> {
        Media::from_sound(rikka_audio_decode::read(path).decode()?)
    }

    pub fn from_sound(sound: Sound) -> Result<Media> {
        if sound.samples().is_empty() {
            return Err(Error::Empty);
        }
        let sound = sound.resampled(MIX_RATE, RESAMPLING);
        let sound = match usize::from(sound.channels()) {
            1 | 2 => sound,
            width => Sound::from_samples(fold_to_stereo(sound.samples(), width), 2, MIX_RATE),
        };
        Ok(Media { sound })
    }

    #[must_use]
    pub fn channels(&self) -> u16 {
        self.sound.channels()
    }

    #[must_use]
    pub fn frames(&self) -> usize {
        self.samples().len() / usize::from(self.channels())
    }

    #[must_use]
    pub fn samples(&self) -> &[f32] {
        self.sound.samples()
    }

    pub(crate) fn is_stereo(&self) -> bool {
        self.channels() == 2
    }

    fn bytes(&self) -> usize {
        std::mem::size_of_val(self.samples())
    }
}

fn fold_to_stereo(samples: &[f32], width: usize) -> Vec<f32> {
    let share = 2.0 / width as f32;
    samples
        .chunks_exact(width)
        .flat_map(|frame| {
            let (left, right) =
                frame
                    .iter()
                    .enumerate()
                    .fold((0.0, 0.0), |(left, right), (channel, sample)| {
                        match channel % 2 {
                            0 => (left + sample * share, right),
                            _ => (left, right + sample * share),
                        }
                    });
            [left, right]
        })
        .collect()
}

#[derive(Clone, Debug)]
pub enum Decoded {
    Pending,
    Ready(Arc<Media>),
    Failed(Arc<str>),
}

pub(crate) type Arrived = Arc<dyn Fn(&Path, &Decoded) + Send + Sync>;

#[derive(Clone)]
pub struct MediaCache {
    inner: Arc<Inner>,
    _decoder: Arc<Worker<Arc<Inner>>>,
}

struct Inner {
    budget: usize,
    closed: AtomicBool,
    state: Mutex<State>,
    changed: Condvar,
    arrived: Mutex<Option<Arrived>>,
}

#[derive(Default)]
struct State {
    known: HashMap<PathBuf, Entry>,
    waiting: VecDeque<PathBuf>,
    generation: u64,
}

struct Entry {
    decoded: Decoded,
    used: u64,
}

impl MediaCache {
    pub fn new(budget: usize) -> Result<MediaCache> {
        let inner = Arc::new(Inner {
            budget,
            closed: AtomicBool::new(false),
            state: Mutex::new(State::default()),
            changed: Condvar::new(),
            arrived: Mutex::new(None),
        });
        let working = Arc::clone(&inner);
        let decoder = Worker::spawn(DECODER, Arc::clone(&inner), move || {
            Ok::<_, Infallible>(move || working.work())
        })?;
        Ok(MediaCache {
            inner,
            _decoder: Arc::new(decoder),
        })
    }

    pub(crate) fn on_arrival(&self, arrived: Arrived) {
        *self.inner.arrived.lock() = Some(arrived);
    }

    pub fn request(&self, path: &Path) {
        let mut state = self.inner.state.lock();
        if !state.ask(path) {
            return;
        }
        state.waiting.push_back(path.to_path_buf());
        drop(state);
        self.inner.changed.notify_all();
    }

    #[must_use]
    pub fn decoded(&self, path: &Path) -> Decoded {
        self.inner
            .state
            .lock()
            .known
            .get(path)
            .map_or(Decoded::Pending, |entry| entry.decoded.clone())
    }

    pub fn keep(&self, live: &BTreeSet<&Path>, held: &BTreeSet<PathBuf>) {
        let mut state = self.inner.state.lock();
        state.generation += 1;
        let now = state.generation;
        state.known.retain(|path, entry| {
            if live.contains(path.as_path()) {
                entry.used = now;
                return true;
            }
            held.contains(path) && !matches!(entry.decoded, Decoded::Pending)
        });
        state.waiting.retain(|path| live.contains(path.as_path()));
        state.evict_resting(live, self.inner.budget);
        let mut asked = false;
        for path in live.iter().rev() {
            if state.ask(path) {
                state.waiting.push_front(path.to_path_buf());
                asked = true;
            }
        }
        drop(state);
        if asked {
            self.inner.changed.notify_all();
        }
    }

    pub fn wait(&self, path: &Path) -> Result<Arc<Media>, Arc<str>> {
        self.request(path);
        let mut state = self.inner.state.lock();
        loop {
            match state.known.get(path).map(|entry| &entry.decoded) {
                Some(Decoded::Ready(media)) => return Ok(Arc::clone(media)),
                Some(Decoded::Failed(reason)) => return Err(Arc::clone(reason)),
                Some(Decoded::Pending) if !self.inner.closed.load(Ordering::Acquire) => {}
                Some(Decoded::Pending) | None => return Err(Arc::from(Error::Stopped.to_string())),
            }
            state = self.inner.changed.wait(state);
        }
    }
}

impl State {
    fn ask(&mut self, path: &Path) -> bool {
        if self.known.contains_key(path) {
            return false;
        }
        let used = self.generation;
        self.known.insert(
            path.to_path_buf(),
            Entry {
                decoded: Decoded::Pending,
                used,
            },
        );
        true
    }

    fn evict_resting(&mut self, live: &BTreeSet<&Path>, budget: usize) {
        let mut resting: Vec<(u64, usize, PathBuf)> = self
            .known
            .iter()
            .filter(|(path, _)| !live.contains(path.as_path()))
            .filter_map(|(path, entry)| match &entry.decoded {
                Decoded::Ready(media) => Some((entry.used, media.bytes(), path.clone())),
                Decoded::Pending | Decoded::Failed(_) => None,
            })
            .collect();
        let mut total: usize = resting.iter().map(|(_, bytes, _)| bytes).sum();
        resting.sort_by_key(|(used, ..)| *used);
        for (_, bytes, path) in resting {
            if total <= budget {
                break;
            }
            self.known.remove(&path);
            total -= bytes;
        }
    }
}

impl Stop for Inner {
    fn stop(&self) {
        self.closed.store(true, Ordering::Release);
        let _state = self.state.lock();
        self.changed.notify_all();
    }
}

impl Inner {
    fn work(&self) {
        while let Some(path) = self.next() {
            let decoded = match Media::decode(&path) {
                Ok(media) => Decoded::Ready(Arc::new(media)),
                Err(error) => {
                    tracing::warn!(%error, path = %path.display(), "cannot decode sound");
                    Decoded::Failed(Arc::from(error.to_string()))
                }
            };
            let kept = {
                let mut state = self.state.lock();
                match state.known.get_mut(&path) {
                    Some(entry) => {
                        entry.decoded = decoded.clone();
                        true
                    }
                    None => false,
                }
            };
            self.changed.notify_all();
            let arrived = self.arrived.lock().clone();
            if let Some(arrived) = arrived.filter(|_| kept) {
                arrived(&path, &decoded);
            }
        }
    }

    fn next(&self) -> Option<PathBuf> {
        let mut state = self.state.lock();
        loop {
            if self.closed.load(Ordering::Acquire) {
                return None;
            }
            if let Some(next) = state.waiting.pop_front() {
                return Some(next);
            }
            state = self.changed.wait(state);
        }
    }
}

impl std::fmt::Debug for MediaCache {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("MediaCache")
            .field("known", &self.inner.state.lock().known.len())
            .finish_non_exhaustive()
    }
}
