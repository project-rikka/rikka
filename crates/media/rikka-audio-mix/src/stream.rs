use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering, fence};
use std::time::Duration;

use crate::atomic::AtomicF64;
use crate::error::{Error, Result};
use crate::frame::{MAX_BLOCK_FRAMES, TAPS, interpolate};
use crate::play_params::PlayParams;
use crate::step::{Position, Step};
use crate::voice::VoiceShared;
use rikka_audio_decode::Decoder;
use rikka_resample::{ResampleQuality, Resampler};
use rikka_ring::{Consumer, Producer};
use rikka_worker::{EventFd, EventNotifier, Stop, Worker, event_fd};

const RING_SECONDS: f64 = 0.5;
const MIN_RING_FRAMES: usize = 1024;
const PRIMING_FRAMES: usize = TAPS - 1;
const WINDOW_FRAMES: usize = TAPS + MAX_BLOCK_FRAMES;

const STREAM_NORMAL: u8 = 0;
const STREAM_SEEK_REQUESTED: u8 = 1;
const STREAM_FLUSHING: u8 = 2;

const DECODER_THREAD: &str = "rikka-audio-stream";

#[derive(Debug)]
pub struct StreamShared {
    state: AtomicU8,
    seek_seconds: AtomicF64,
    seeks: AtomicU64,
    base_seconds: AtomicF64,
    consumed_frames: AtomicU64,
    flushes: AtomicU64,
    ended: AtomicBool,
    closed: AtomicBool,
    underruns: AtomicU32,
    output_rate: u32,
    duration: Option<Duration>,
    producer: EventFd,
    producer_bell: EventNotifier,
    room_wanted: AtomicUsize,
}

impl StreamShared {
    pub fn new(output_rate: u32, duration: Option<Duration>) -> std::io::Result<Self> {
        let (producer_bell, producer) = event_fd()?;
        Ok(StreamShared {
            state: AtomicU8::new(STREAM_NORMAL),
            seek_seconds: AtomicF64::new(0.0),
            seeks: AtomicU64::new(0),
            base_seconds: AtomicF64::new(0.0),
            consumed_frames: AtomicU64::new(0),
            flushes: AtomicU64::new(0),
            ended: AtomicBool::new(false),
            closed: AtomicBool::new(false),
            underruns: AtomicU32::new(0),
            output_rate,
            duration,
            producer,
            producer_bell,
            room_wanted: AtomicUsize::new(0),
        })
    }

    pub fn notify_producer(&self) {
        if let Err(error) = self.producer_bell.notify() {
            tracing::warn!("failed to wake the audio producer: {error}");
        }
    }

    pub fn wait_for_producer(&self, timeout: Option<Duration>) {
        let waited = match timeout {
            Some(timeout) => self.producer.wait_timeout(timeout),
            None => self.producer.wait(),
        };
        if let Err(error) = waited {
            tracing::warn!("failed to wait for the audio callback: {error}");
        }
        self.producer.drain();
    }

    pub fn wait_for_room(&self, ring: &Producer<f32>, needed: usize, timeout: Option<Duration>) {
        self.room_wanted.store(needed, Ordering::SeqCst);
        fence(Ordering::SeqCst);
        if ring.free() < needed {
            self.wait_for_producer(timeout);
        }
        self.room_wanted.store(0, Ordering::SeqCst);
    }

    pub fn arm_room(&self, ring: &Producer<f32>, needed: usize) {
        self.producer.drain();
        self.room_wanted.store(needed, Ordering::SeqCst);
        fence(Ordering::SeqCst);
        if ring.free() >= needed {
            self.notify_producer();
        }
    }

    #[must_use]
    pub fn producer(&self) -> &EventFd {
        &self.producer
    }

    fn release_room(&self, free: usize) {
        fence(Ordering::SeqCst);
        let needed = self.room_wanted.load(Ordering::SeqCst);
        if needed != 0
            && free >= needed
            && self
                .room_wanted
                .compare_exchange(needed, 0, Ordering::SeqCst, Ordering::Relaxed)
                .is_ok()
        {
            self.notify_producer();
        }
    }

    pub fn request_seek(&self, seconds: f64) {
        self.seek_seconds.set(seconds.max(0.0));
        self.seeks.fetch_add(1, Ordering::AcqRel);
        self.state.store(STREAM_SEEK_REQUESTED, Ordering::Release);
        self.notify_producer();
    }

    pub fn request_flush(&self) {
        self.base_seconds.set(self.position().as_secs_f64());
        self.flushes.fetch_add(1, Ordering::AcqRel);
        self.state.store(STREAM_FLUSHING, Ordering::Release);
        self.notify_producer();
    }

    pub fn end(&self) {
        self.ended.store(true, Ordering::Release);
    }

    fn close(&self) {
        self.closed.store(true, Ordering::Release);
        self.notify_producer();
    }

    fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }

    #[must_use]
    pub fn flushes(&self) -> u64 {
        self.flushes.load(Ordering::Acquire)
    }

    #[must_use]
    pub fn is_flushing(&self) -> bool {
        self.state.load(Ordering::Acquire) == STREAM_FLUSHING
    }
    #[must_use]
    pub fn position(&self) -> Duration {
        if self.output_rate == 0 {
            return Duration::ZERO;
        }
        let consumed = self.consumed_frames.load(Ordering::Relaxed);
        let mut seconds = self.base_seconds.get() + consumed as f64 / self.output_rate as f64;
        if let Some(duration) = self.duration {
            let end = duration.as_secs_f64();
            if seconds > end && end > 0.0 {
                seconds %= end;
            }
        }
        Duration::from_secs_f64(seconds.max(0.0))
    }

    #[must_use]
    pub fn underruns(&self) -> u32 {
        self.underruns.load(Ordering::Relaxed)
    }

    #[must_use]
    pub fn duration(&self) -> Option<Duration> {
        self.duration
    }
}

struct Closing(Arc<StreamShared>);

impl Stop for Closing {
    fn stop(&self) {
        self.0.close();
    }
}

pub struct StreamSource {
    _decoding: Option<Worker<Closing>>,
    ring: Consumer<f32>,
    shared: Arc<StreamShared>,
    channels: usize,
    window: Vec<f32>,
    held: usize,
    position: Position,
    primed: bool,
    popped_this_block: usize,
}

impl StreamSource {
    pub fn open(
        mut decoder: Decoder,
        params: &PlayParams,
        voice: Arc<VoiceShared>,
        output_rate: u32,
        resampler: ResampleQuality,
    ) -> Result<StreamSource> {
        let info = *decoder.info();

        let initial_seconds = match params.start_at {
            Some(position) if !position.is_zero() => decoder.seek(position)?.as_secs_f64(),
            _ => 0.0,
        };

        let channels = info.channels.max(1);
        let ring_capacity =
            ((output_rate as f64 * RING_SECONDS) as usize).max(MIN_RING_FRAMES) * channels as usize;
        let (producer, consumer) = rikka_ring::channel::<f32>(ring_capacity);

        let shared = Arc::new(StreamShared::new(output_rate, info.duration)?);
        shared.base_seconds.set(initial_seconds);

        let source_rate = info.sample_rate;
        let worker_shared = shared.clone();
        let decoding = Worker::spawn(DECODER_THREAD, Closing(shared.clone()), move || {
            Ok::<_, std::convert::Infallible>(move || {
                DecoderWorker {
                    resampler: Resampler::with_quality(
                        resampler,
                        source_rate,
                        output_rate,
                        channels,
                    ),
                    decoder,
                    ring: producer,
                    shared: worker_shared,
                    voice,
                    outbox: Vec::new(),
                    outbox_read: 0,
                    decode_buf: Vec::new(),
                }
                .run();
            })
        })
        .map_err(|source| Error::Thread {
            name: DECODER_THREAD,
            source,
        })?;

        let mut source = StreamSource::fed(consumer, shared, channels as usize);
        source._decoding = Some(decoding);
        Ok(source)
    }

    #[must_use]
    pub fn fed(ring: Consumer<f32>, shared: Arc<StreamShared>, channels: usize) -> StreamSource {
        StreamSource {
            _decoding: None,
            ring,
            shared,
            channels,
            window: vec![0.0; WINDOW_FRAMES * channels],
            held: 0,
            position: Position::ZERO,
            primed: false,
            popped_this_block: 0,
        }
    }
    #[must_use]
    pub fn shared(&self) -> &Arc<StreamShared> {
        &self.shared
    }

    pub(crate) fn channels(&self) -> usize {
        self.channels
    }

    pub(crate) fn service_flush(&mut self) -> bool {
        if self.shared.state.load(Ordering::Acquire) != STREAM_FLUSHING {
            return false;
        }
        self.ring.clear();
        if self.ring.is_empty() {
            self.shared.consumed_frames.store(0, Ordering::Relaxed);
            self.primed = false;
            self.held = 0;
            self.position = Position::ZERO;
            let flushed = self.shared.state.compare_exchange(
                STREAM_FLUSHING,
                STREAM_NORMAL,
                Ordering::AcqRel,
                Ordering::Acquire,
            );
            self.shared.notify_producer();
            return flushed.is_err();
        }
        true
    }

    pub(crate) fn is_exhausted(&self) -> bool {
        self.shared.ended.load(Ordering::Acquire)
            && self.ring.is_empty()
            && self.shared.state.load(Ordering::Relaxed) == STREAM_NORMAL
    }

    pub(crate) fn fill(&mut self, step: Step, block: &mut [f32]) -> usize {
        let wanted = block.len() / self.channels;
        if wanted == 0 {
            return 0;
        }
        if !self.primed {
            self.window[..self.channels].fill(0.0);
            self.held = 1;
            if self.pop_frames(PRIMING_FRAMES) < PRIMING_FRAMES {
                return 0;
            }
            self.position = Position::ZERO;
            self.primed = true;
        }
        let mut produced = 0;
        loop {
            produced += self.render(step, &mut block[produced * self.channels..]);
            if produced == wanted {
                return produced;
            }
            self.compact();
            let remaining = (wanted - produced) as u64;
            let last = self
                .position
                .advanced_by(step, remaining as usize - 1)
                .frame();
            let needed = (last as usize + TAPS).min(WINDOW_FRAMES);
            self.pop_frames(needed.saturating_sub(self.held));
            if self.position.frame() as usize + TAPS > self.held {
                self.primed = false;
                if !self.shared.ended.load(Ordering::Relaxed) {
                    self.shared.underruns.fetch_add(1, Ordering::Relaxed);
                }
                return produced;
            }
        }
    }

    fn render(&mut self, step: Step, block: &mut [f32]) -> usize {
        let channels = self.channels;
        let wanted = block.len() / channels;
        let mut produced = 0;
        while produced < wanted {
            let at = self.position.frame() as usize;
            if at + TAPS > self.held {
                break;
            }
            if step == Step::ONE && self.position.is_whole() {
                let run = (wanted - produced).min(self.held - at - (TAPS - 1));
                block[produced * channels..(produced + run) * channels]
                    .copy_from_slice(&self.window[(at + 1) * channels..(at + 1 + run) * channels]);
                self.position = self.position.plus_frames(run);
                produced += run;
                continue;
            }
            let taps: [&[f32]; TAPS] = std::array::from_fn(|tap| {
                &self.window[(at + tap) * channels..(at + tap + 1) * channels]
            });
            interpolate(
                taps,
                self.position.fraction(),
                &mut block[produced * channels..(produced + 1) * channels],
            );
            self.position = self.position.advanced(step);
            produced += 1;
        }
        produced
    }

    fn compact(&mut self) {
        let dropped = (self.position.frame() as usize).min(self.held);
        if dropped == 0 {
            return;
        }
        self.window
            .copy_within(dropped * self.channels..self.held * self.channels, 0);
        self.held -= dropped;
        self.position = self.position.minus_frames(dropped);
    }

    fn pop_frames(&mut self, frames: usize) -> usize {
        let frames = frames
            .min(self.ring.len() / self.channels)
            .min(WINDOW_FRAMES - self.held);
        let start = self.held * self.channels;
        self.ring
            .pop_slice(&mut self.window[start..start + frames * self.channels]);
        self.held += frames;
        self.popped_this_block += frames;
        frames
    }

    pub(crate) fn publish_position(&mut self) {
        if self.popped_this_block > 0 {
            self.shared
                .consumed_frames
                .fetch_add(self.popped_this_block as u64, Ordering::Relaxed);
            self.popped_this_block = 0;
            self.shared.release_room(self.ring.free());
        }
    }
}

impl Drop for StreamSource {
    fn drop(&mut self) {
        self.shared.notify_producer();
    }
}

impl std::fmt::Debug for StreamSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StreamSource")
            .field("channels", &self.channels)
            .field("queued", &self.ring.len())
            .finish_non_exhaustive()
    }
}

struct DecoderWorker {
    decoder: Decoder,
    resampler: Resampler,
    ring: Producer<f32>,
    shared: Arc<StreamShared>,
    voice: Arc<VoiceShared>,
    outbox: Vec<f32>,
    outbox_read: usize,
    decode_buf: Vec<f32>,
}

impl DecoderWorker {
    fn run(mut self) {
        loop {
            if self.voice_gone() {
                return;
            }
            match self.shared.state.load(Ordering::Acquire) {
                STREAM_SEEK_REQUESTED => self.handle_seek(),
                STREAM_FLUSHING => self.shared.wait_for_producer(None),
                _ => self.pump(),
            }
        }
    }

    fn voice_gone(&self) -> bool {
        self.shared.is_closed() || self.voice.is_finished() || self.voice.is_stopping()
    }

    fn wait_for_drain(&self) {
        if self.voice.is_paused() {
            self.shared.wait_for_producer(None);
            return;
        }
        let pending = self.outbox.len() - self.outbox_read;
        let half_ring = (self.ring.free() + self.ring.len()) / 2;
        self.shared
            .wait_for_room(&self.ring, pending.min(half_ring), None);
    }

    fn handle_seek(&mut self) {
        let asked = self.shared.seeks.load(Ordering::Acquire);
        let target = self.shared.seek_seconds.get();
        self.outbox.clear();
        self.outbox_read = 0;
        self.resampler.reset();
        let actual = match self.decoder.seek(Duration::from_secs_f64(target.max(0.0))) {
            Ok(actual) => actual.as_secs_f64(),
            Err(err) => {
                tracing::warn!("stream seek failed: {err}");
                target
            }
        };
        if self.shared.seeks.load(Ordering::Acquire) != asked {
            return;
        }
        self.shared.ended.store(false, Ordering::Relaxed);
        self.shared.base_seconds.set(actual);
        self.shared.state.store(STREAM_FLUSHING, Ordering::Release);
        if self.shared.seeks.load(Ordering::Acquire) != asked {
            self.shared
                .state
                .store(STREAM_SEEK_REQUESTED, Ordering::Release);
        }
    }

    fn pump(&mut self) {
        if self.outbox_read < self.outbox.len() {
            let pushed = self.ring.push_slice(&self.outbox[self.outbox_read..]);
            self.outbox_read += pushed;
            if self.outbox_read < self.outbox.len() {
                self.wait_for_drain();
            }
            return;
        }
        self.outbox.clear();
        self.outbox_read = 0;

        if self.shared.ended.load(Ordering::Relaxed) {
            if self.voice.is_looping() {
                self.shared.request_seek(0.0);
            } else {
                self.shared.wait_for_producer(None);
            }
            return;
        }

        self.decode_buf.clear();
        match self.decoder.read(&mut self.decode_buf) {
            Ok(true) => {
                self.resampler.process(&self.decode_buf, &mut self.outbox);
            }
            Ok(false) if self.voice.is_looping() => {
                if let Err(err) = self.decoder.seek(Duration::ZERO) {
                    tracing::warn!("stream loop seek failed: {err}");
                    self.finish_tail();
                }
            }
            Ok(false) => self.finish_tail(),
            Err(err) => {
                tracing::warn!("stream decode failed: {err}");
                self.finish_tail();
            }
        }
    }

    fn finish_tail(&mut self) {
        self.resampler.flush(&mut self.outbox);
        self.shared.ended.store(true, Ordering::Release);
    }
}
