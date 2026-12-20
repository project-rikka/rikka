use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering, fence};
use std::time::{Duration, Instant};

use crate::atomic::AtomicF64;
use crate::error::{Error, Result};
use crate::frame::{MAX_BLOCK_FRAMES, TAPS, interpolate};
use crate::play_params::PlayParams;
use crate::step::{Position, Step};
use crate::time::{duration_to_frames, frames_to_duration};
use crate::voice::VoiceShared;
use rikka_audio_decode::{Decoder, Interrupter};
use rikka_resample::{ResampleQuality, Resampler};
use rikka_ring::{Consumer, Producer};
use rikka_worker::{EventFd, EventNotifier, Stop, Worker, event_fd};

const MIN_RING_FRAMES: usize = 1024;
const PRIMING_FRAMES: usize = TAPS - 1;
const WINDOW_FRAMES: usize = TAPS + MAX_BLOCK_FRAMES;
const NO_SEAM: u64 = u64::MAX;

const STREAM_NORMAL: u8 = 0;
const STREAM_SEEK_REQUESTED: u8 = 1;
const STREAM_FLUSHING: u8 = 2;

const LAP_RESET: u8 = 0;
const LAP_KEEP: u8 = 1;
const LAP_ADVANCE: u8 = 2;

const DECODER_THREAD: &str = "rikka-audio-stream";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Buffering {
    pub ring: Duration,
    pub start: Duration,
    pub resume: Duration,
}

impl Buffering {
    pub const LOCAL: Buffering = Buffering {
        ring: Duration::from_millis(500),
        start: Duration::from_millis(50),
        resume: Duration::from_millis(50),
    };

    pub const REMOTE: Buffering = Buffering {
        ring: Duration::from_secs(4),
        start: Duration::from_millis(250),
        resume: Duration::from_secs(1),
    };

    const FED: Buffering = Buffering {
        ring: Duration::ZERO,
        start: Duration::ZERO,
        resume: Duration::ZERO,
    };
}

#[derive(Clone, Copy, Debug)]
pub struct StreamReading {
    pub base: Duration,
    pub lap: u64,
    pub start: u64,
    pub end: u64,
    pub stamp: Instant,
}

#[derive(Debug)]
struct Snapshot {
    sequence: AtomicU64,
    base: AtomicF64,
    lap: AtomicU64,
    start: AtomicU64,
    end: AtomicU64,
    stamp_ns: AtomicU64,
}

#[derive(Debug)]
pub struct StreamShared {
    state: AtomicU8,
    seek_seconds: AtomicF64,
    seeks: AtomicU64,
    next_lap: AtomicU8,
    base_seconds: AtomicF64,
    snapshot: Snapshot,
    seam: AtomicU64,
    held_at_seam: AtomicBool,
    flushes: AtomicU64,
    buffered_for: AtomicU64,
    starving: AtomicBool,
    ended: AtomicBool,
    closed: AtomicBool,
    underruns: AtomicU32,
    output_rate: u32,
    duration: Option<Duration>,
    start_frames: usize,
    resume_frames: usize,
    interrupter: Option<Interrupter>,
    epoch: Instant,
    producer: EventFd,
    producer_bell: EventNotifier,
    room_wanted: AtomicUsize,
}

impl StreamShared {
    pub fn new(output_rate: u32, duration: Option<Duration>) -> std::io::Result<Self> {
        let fed = StreamShared::buffered(output_rate, duration, Buffering::FED, usize::MAX, None)?;
        fed.buffered_for.store(0, Ordering::Release);
        Ok(fed)
    }

    fn buffered(
        output_rate: u32,
        duration: Option<Duration>,
        buffering: Buffering,
        ring_frames: usize,
        interrupter: Option<Interrupter>,
    ) -> std::io::Result<Self> {
        let (producer_bell, producer) = event_fd()?;
        let frames = |span: Duration| {
            usize::try_from(duration_to_frames(span, output_rate))
                .unwrap_or(usize::MAX)
                .min(ring_frames / 2)
        };
        Ok(StreamShared {
            state: AtomicU8::new(STREAM_NORMAL),
            seek_seconds: AtomicF64::new(0.0),
            seeks: AtomicU64::new(0),
            next_lap: AtomicU8::new(LAP_RESET),
            base_seconds: AtomicF64::new(0.0),
            snapshot: Snapshot {
                sequence: AtomicU64::new(0),
                base: AtomicF64::new(0.0),
                lap: AtomicU64::new(0),
                start: AtomicU64::new(0),
                end: AtomicU64::new(0),
                stamp_ns: AtomicU64::new(0),
            },
            seam: AtomicU64::new(NO_SEAM),
            held_at_seam: AtomicBool::new(false),
            flushes: AtomicU64::new(0),
            buffered_for: AtomicU64::new(u64::MAX),
            starving: AtomicBool::new(false),
            ended: AtomicBool::new(false),
            closed: AtomicBool::new(false),
            underruns: AtomicU32::new(0),
            output_rate,
            duration,
            start_frames: frames(buffering.start),
            resume_frames: frames(buffering.resume),
            interrupter,
            epoch: Instant::now(),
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
        self.next_lap.store(LAP_RESET, Ordering::Release);
        self.post_seek(seconds);
    }

    fn request_restart(&self) {
        self.next_lap.store(LAP_ADVANCE, Ordering::Release);
        self.post_seek(0.0);
    }

    fn post_seek(&self, seconds: f64) {
        if let Some(interrupter) = &self.interrupter {
            interrupter.abort();
        }
        self.seek_seconds.set(seconds.max(0.0));
        self.seeks.fetch_add(1, Ordering::AcqRel);
        self.state.store(STREAM_SEEK_REQUESTED, Ordering::Release);
        self.notify_producer();
    }

    pub fn request_flush(&self) {
        self.base_seconds.set(self.position().as_secs_f64());
        self.next_lap.store(LAP_KEEP, Ordering::Release);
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
        if let Some(interrupter) = &self.interrupter {
            interrupter.interrupt();
        }
    }

    fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }

    fn is_settled(&self) -> bool {
        self.state.load(Ordering::Acquire) == STREAM_NORMAL
    }

    fn awaits_consumer(&self) -> bool {
        self.ended.load(Ordering::Acquire) || self.held_at_seam.load(Ordering::Acquire)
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
    pub fn is_buffered(&self) -> bool {
        self.is_settled()
            && self.buffered_for.load(Ordering::Acquire) == self.seeks.load(Ordering::Acquire)
    }

    #[must_use]
    pub fn is_starving(&self) -> bool {
        self.starving.load(Ordering::Acquire)
    }

    #[must_use]
    pub fn reading(&self) -> StreamReading {
        match self.state.load(Ordering::Acquire) {
            STREAM_SEEK_REQUESTED => self.held_at(self.seek_seconds.get()),
            STREAM_FLUSHING => self.held_at(self.base_seconds.get()),
            _ => self.published(),
        }
    }

    #[must_use]
    pub fn position(&self) -> Duration {
        let reading = self.reading();
        reading.base + frames_to_duration(reading.end, self.output_rate)
    }

    #[must_use]
    pub fn output_rate(&self) -> u32 {
        self.output_rate
    }

    #[must_use]
    pub fn underruns(&self) -> u32 {
        self.underruns.load(Ordering::Relaxed)
    }

    #[must_use]
    pub fn duration(&self) -> Option<Duration> {
        self.duration
    }

    fn held_at(&self, seconds: f64) -> StreamReading {
        StreamReading {
            base: Duration::from_secs_f64(seconds.max(0.0)),
            lap: self.snapshot.lap.load(Ordering::Relaxed),
            start: 0,
            end: 0,
            stamp: Instant::now(),
        }
    }

    fn published(&self) -> StreamReading {
        let snapshot = &self.snapshot;
        loop {
            let before = snapshot.sequence.load(Ordering::Acquire);
            if before % 2 == 1 {
                std::hint::spin_loop();
                continue;
            }
            let base = snapshot.base.get();
            let lap = snapshot.lap.load(Ordering::Relaxed);
            let start = snapshot.start.load(Ordering::Relaxed);
            let end = snapshot.end.load(Ordering::Relaxed);
            let stamp_ns = snapshot.stamp_ns.load(Ordering::Relaxed);
            fence(Ordering::Acquire);
            if snapshot.sequence.load(Ordering::Relaxed) == before {
                return StreamReading {
                    base: Duration::from_secs_f64(base.max(0.0)),
                    lap,
                    start,
                    end,
                    stamp: self.epoch + Duration::from_nanos(stamp_ns),
                };
            }
        }
    }

    fn publish(&self, base: f64, lap: u64, start: u64, end: u64) {
        let snapshot = &self.snapshot;
        let stamp_ns = u64::try_from(self.epoch.elapsed().as_nanos()).unwrap_or(u64::MAX);
        let sequence = snapshot.sequence.load(Ordering::Relaxed);
        snapshot.sequence.store(sequence + 1, Ordering::Relaxed);
        fence(Ordering::Release);
        snapshot.base.set(base);
        snapshot.lap.store(lap, Ordering::Relaxed);
        snapshot.start.store(start, Ordering::Relaxed);
        snapshot.end.store(end, Ordering::Relaxed);
        snapshot.stamp_ns.store(stamp_ns, Ordering::Relaxed);
        snapshot.sequence.store(sequence + 2, Ordering::Release);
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
    gate: usize,
    rendered: Position,
    published_end: u64,
    base: f64,
    lap: u64,
}

impl StreamSource {
    pub fn open(
        mut decoder: Decoder,
        params: &PlayParams,
        voice: Arc<VoiceShared>,
        output_rate: u32,
        resampler: ResampleQuality,
        buffering: Buffering,
    ) -> Result<StreamSource> {
        let info = *decoder.info();

        let initial_seconds = match params.start_at {
            Some(position) if !position.is_zero() => decoder.seek(position)?.as_secs_f64(),
            _ => 0.0,
        };

        let channels = info.channels.max(1);
        let ring_frames = usize::try_from(duration_to_frames(buffering.ring, output_rate))
            .unwrap_or(usize::MAX)
            .max(MIN_RING_FRAMES);
        let (producer, consumer) = rikka_ring::channel::<f32>(ring_frames * usize::from(channels));

        let shared = Arc::new(StreamShared::buffered(
            output_rate,
            info.duration,
            buffering,
            ring_frames,
            decoder.interrupter(),
        )?);
        shared.base_seconds.set(initial_seconds);
        shared.snapshot.base.set(initial_seconds);

        let source_rate = info.sample_rate;
        let worker_shared = shared.clone();
        let closing = Closing(shared.clone());
        let decoding = Worker::spawn(DECODER_THREAD, closing, move || {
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
                    channels: usize::from(channels),
                    outbox: Vec::new(),
                    outbox_read: 0,
                    decode_buf: Vec::new(),
                    pushed: 0,
                }
                .run();
            })
        })
        .map_err(|source| Error::Thread {
            name: DECODER_THREAD,
            source,
        })?;

        let mut source = StreamSource::fed(consumer, shared, usize::from(channels));
        source.base = initial_seconds;
        source.gate = source.shared.start_frames;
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
            gate: 0,
            rendered: Position::ZERO,
            published_end: 0,
            base: 0.0,
            lap: 0,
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
        match self.shared.state.load(Ordering::Acquire) {
            STREAM_SEEK_REQUESTED => {
                self.ring.clear();
                true
            }
            STREAM_FLUSHING => self.complete_flush(),
            _ => false,
        }
    }

    fn complete_flush(&mut self) -> bool {
        self.ring.clear();
        if !self.ring.is_empty() {
            return true;
        }
        self.primed = false;
        self.held = 0;
        self.position = Position::ZERO;
        self.rendered = Position::ZERO;
        self.published_end = 0;
        self.gate = self.shared.start_frames;
        self.shared.starving.store(false, Ordering::Release);
        self.base = self.shared.base_seconds.get();
        self.lap = match self.shared.next_lap.load(Ordering::Acquire) {
            LAP_RESET => 0,
            LAP_ADVANCE => self.lap + 1,
            _ => self.lap,
        };
        self.shared.seam.store(NO_SEAM, Ordering::Release);
        self.shared.publish(self.base, self.lap, 0, 0);
        let flushed = self.shared.state.compare_exchange(
            STREAM_FLUSHING,
            STREAM_NORMAL,
            Ordering::AcqRel,
            Ordering::Acquire,
        );
        self.shared.notify_producer();
        flushed.is_err()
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
        if self.gate > 0 {
            if self.ring.len() / self.channels < self.gate && !self.shared.awaits_consumer() {
                return 0;
            }
            self.gate = 0;
            self.shared.starving.store(false, Ordering::Release);
        }
        let produced = self.render_block(step, block, wanted);
        self.rendered = self.rendered.advanced_by(step, produced);
        produced
    }

    fn render_block(&mut self, step: Step, block: &mut [f32], wanted: usize) -> usize {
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
                    self.gate = self.shared.resume_frames;
                    if self.gate > 0 {
                        self.shared.starving.store(true, Ordering::Release);
                    }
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
        let mut start = self.published_end;
        let mut end = self.rendered.frame();
        let seam = self.shared.seam.load(Ordering::Acquire);
        if seam != NO_SEAM && end >= seam {
            self.rendered = self.rendered.minus_frames(seam as usize);
            self.lap += 1;
            self.base = 0.0;
            start = start.saturating_sub(seam);
            end -= seam;
            self.shared.seam.store(NO_SEAM, Ordering::Release);
            self.shared.notify_producer();
        }
        self.published_end = end;
        self.shared.publish(self.base, self.lap, start, end);
        if self.popped_this_block > 0 {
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
    channels: usize,
    outbox: Vec<f32>,
    outbox_read: usize,
    decode_buf: Vec<f32>,
    pushed: u64,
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

    fn is_interrupted(&self) -> bool {
        self.voice_gone() || self.shared.state.load(Ordering::Acquire) != STREAM_NORMAL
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
        self.pushed = 0;
        self.shared.held_at_seam.store(false, Ordering::Release);
        self.resampler.reset();
        if let Some(interrupter) = &self.shared.interrupter {
            interrupter.resume();
        }
        let actual = match self.decoder.seek(Duration::from_secs_f64(target.max(0.0))) {
            Ok(actual) => actual.as_secs_f64(),
            Err(error) => {
                if self.shared.seeks.load(Ordering::Acquire) != asked || self.voice_gone() {
                    return;
                }
                tracing::warn!("stream seek failed: {error}");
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
            self.pushed += (pushed / self.channels) as u64;
            self.announce_buffered();
            if self.outbox_read < self.outbox.len() {
                self.wait_for_drain();
            }
            return;
        }
        self.outbox.clear();
        self.outbox_read = 0;

        if self.shared.ended.load(Ordering::Relaxed) {
            if self.voice.is_looping() {
                self.shared.request_restart();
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
            Ok(false) | Err(_) if self.is_interrupted() => {}
            Ok(false) if self.voice.is_looping() => self.loop_around(),
            Ok(false) => self.finish_tail(),
            Err(err) => {
                tracing::warn!("stream decode failed: {err}");
                self.finish_tail();
            }
        }
    }

    fn loop_around(&mut self) {
        if self.shared.seam.load(Ordering::Acquire) != NO_SEAM {
            self.shared.held_at_seam.store(true, Ordering::Release);
            self.announce_buffered();
            self.shared.wait_for_producer(None);
            return;
        }
        self.shared.held_at_seam.store(false, Ordering::Release);
        match self.decoder.seek(Duration::ZERO) {
            Ok(_) => {
                self.shared.seam.store(self.pushed, Ordering::Release);
                self.pushed = 0;
            }
            Err(error) => {
                tracing::warn!("stream loop seek failed: {error}");
                self.finish_tail();
            }
        }
    }

    fn finish_tail(&mut self) {
        self.resampler.flush(&mut self.outbox);
        self.shared.ended.store(true, Ordering::Release);
        self.announce_buffered();
    }

    fn announce_buffered(&self) {
        let asked = self.shared.seeks.load(Ordering::Acquire);
        if self.shared.buffered_for.load(Ordering::Acquire) == asked || !self.shared.is_settled() {
            return;
        }
        let queued = self.ring.len() / self.channels;
        if queued < self.shared.start_frames && !self.shared.awaits_consumer() {
            return;
        }
        self.shared.buffered_for.store(asked, Ordering::Release);
        self.voice.listeners().buffered();
    }
}
