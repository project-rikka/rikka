use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering, fence};

use rikka_hifi_core::Playhead;
use rikka_ring::{Consumer, Producer};

const HEADER: usize = size_of::<u64>() + size_of::<u32>();
const CHUNKS: usize = 1024;

#[derive(Debug, Default)]
struct Shared {
    listened: AtomicBool,
    sequence: AtomicU64,
    position: AtomicU64,
    at: AtomicU64,
    running: AtomicBool,
}

impl Shared {
    fn publish(&self, playhead: Option<Playhead>) {
        let sequence = self.sequence.load(Ordering::Relaxed);
        self.sequence
            .store(sequence.wrapping_add(1), Ordering::Relaxed);
        fence(Ordering::Release);
        if let Some(playhead) = playhead {
            self.position.store(playhead.position, Ordering::Relaxed);
            self.at.store(playhead.at, Ordering::Relaxed);
        }
        self.running.store(playhead.is_some(), Ordering::Relaxed);
        self.sequence
            .store(sequence.wrapping_add(2), Ordering::Release);
    }

    fn playhead(&self) -> Option<Playhead> {
        loop {
            let before = self.sequence.load(Ordering::Acquire);
            if before % 2 == 1 {
                std::hint::spin_loop();
                continue;
            }
            let playhead = self.running.load(Ordering::Relaxed).then(|| Playhead {
                position: self.position.load(Ordering::Relaxed),
                at: self.at.load(Ordering::Relaxed),
            });
            fence(Ordering::Acquire);
            if self.sequence.load(Ordering::Relaxed) == before {
                return playhead;
            }
        }
    }
}

pub(crate) struct Feed {
    shared: Arc<Shared>,
    queue: Producer<u8>,
    unit: usize,
}

pub(super) struct Intake {
    shared: Arc<Shared>,
    queue: Consumer<u8>,
    unit: usize,
    chunk: Option<Chunk>,
}

pub(super) struct Listening(Arc<Shared>);

impl Listening {
    pub(super) fn set(&self, listened: bool) {
        self.0.listened.store(listened, Ordering::Release);
    }
}

#[derive(Clone, Copy)]
struct Chunk {
    first: u64,
    frames: u64,
}

impl Chunk {
    fn read(header: &[u8; HEADER]) -> Chunk {
        let mut first = [0; 8];
        first.copy_from_slice(&header[..8]);
        let mut frames = [0; 4];
        frames.copy_from_slice(&header[8..]);
        Chunk {
            first: u64::from_le_bytes(first),
            frames: u64::from(u32::from_le_bytes(frames)),
        }
    }
}

pub(super) fn open(unit: usize, frames: usize) -> (Feed, Intake) {
    let shared = Arc::new(Shared::default());
    let unit = unit.max(1);
    let (producer, consumer) = rikka_ring::channel(frames * unit + CHUNKS * HEADER);
    (
        Feed {
            shared: Arc::clone(&shared),
            queue: producer,
            unit,
        },
        Intake {
            shared,
            queue: consumer,
            unit,
            chunk: None,
        },
    )
}

impl Feed {
    pub(crate) fn forward(&mut self, first: u64, frames: u64, units: &[u8]) {
        if frames == 0 || !self.shared.listened.load(Ordering::Acquire) {
            return;
        }
        let Ok(count) = u32::try_from(frames) else {
            return;
        };
        let Some(units) = units.get(..count as usize * self.unit) else {
            return;
        };
        if self.queue.free() < HEADER + units.len() {
            return;
        }
        let mut header = [0; HEADER];
        header[..8].copy_from_slice(&first.to_le_bytes());
        header[8..].copy_from_slice(&count.to_le_bytes());
        self.queue.push_slice(&header);
        self.queue.push_slice(units);
    }

    pub(crate) fn publish(&self, playhead: Option<Playhead>) {
        self.shared.publish(playhead);
    }
}

impl Intake {
    pub(super) fn playhead(&self) -> Option<Playhead> {
        self.shared.playhead()
    }

    pub(super) fn listening(&self) -> Listening {
        Listening(Arc::clone(&self.shared))
    }

    pub(super) fn receive(&mut self, scratch: &mut [u8], mut heard: impl FnMut(u64, &[u8])) {
        let most = scratch.len() / self.unit;
        loop {
            let chunk = match self.chunk {
                Some(chunk) => chunk,
                None if self.queue.len() >= HEADER => {
                    let mut header = [0; HEADER];
                    self.queue.pop_slice(&mut header);
                    Chunk::read(&header)
                }
                None => return,
            };
            let ready = (self.queue.len() / self.unit)
                .min(most)
                .min(usize::try_from(chunk.frames).unwrap_or(usize::MAX));
            if ready == 0 {
                self.chunk = Some(chunk);
                return;
            }
            let bytes = &mut scratch[..ready * self.unit];
            self.queue.pop_slice(bytes);
            heard(chunk.first, bytes);
            let rest = Chunk {
                first: chunk.first + ready as u64,
                frames: chunk.frames - ready as u64,
            };
            self.chunk = (rest.frames > 0).then_some(rest);
        }
    }
}
