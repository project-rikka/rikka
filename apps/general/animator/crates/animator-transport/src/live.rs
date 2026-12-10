#[cfg(unix)]
use std::os::fd::AsFd;
#[cfg(windows)]
use std::os::windows::io::AsHandle;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering, fence};
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

use animator_sound::{Arrangement, PoseTrack, Poses};
use rikka_audio::{AudioEngine, AudioFeed, EngineConfig, PlaybackHandle};
use rikka_spatial_audio::QUANTUM;
use rikka_worker::{EventFd, EventNotifier, Stop, Worker};

use crate::error::Result;
use crate::media::Media;
use crate::meter::MeterBank;
use crate::mixer::{MIX_CHANNELS, MIX_RATE, Mixer, shipped_hrtf, time_of_sample};
use crate::notice::{Notice, Notices};

const RENDERER: &str = "rikka-animator-mix";
const LEAD: Duration = Duration::from_millis(100);
const CHUNK_QUANTA: u64 = 8;
const GRID: u64 = QUANTUM as u64;
const SEQLOCK_ATTEMPTS: usize = 8;

pub(crate) enum Command {
    Arrange(Arc<Arrangement>),
    Media(PathBuf, Arc<Media>),
    Hear(Poses),
    Play(u64),
    Pause,
    Seek(u64),
    Loop(Option<Lap>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Lap {
    pub(crate) start: u64,
    pub(crate) end: u64,
}

#[derive(Clone)]
pub(crate) struct Line {
    pub(crate) commands: Sender<Command>,
    pub(crate) wake: EventNotifier,
    pub(crate) open: Arc<AtomicBool>,
}

impl Line {
    pub(crate) fn send(&self, command: Command) {
        if self.commands.send(command).is_err() {
            return;
        }
        if let Err(error) = self.wake.notify() {
            tracing::debug!(%error, "cannot wake the sound thread");
        }
    }
}

pub(crate) struct Live {
    handle: PlaybackHandle,
    heard: Arc<Heard>,
    engine: AudioEngine,
    _worker: Worker<Arc<Halt>>,
}

pub(crate) struct Opening {
    pub(crate) commands: Receiver<Command>,
    pub(crate) events: EventFd,
    pub(crate) wake: EventNotifier,
    pub(crate) meters: Arc<MeterBank>,
    pub(crate) notices: Notices,
    pub(crate) volume: f32,
}

impl Live {
    pub(crate) fn start(opening: Opening) -> Result<Live> {
        let Opening {
            commands,
            events,
            wake,
            meters,
            notices,
            volume,
        } = opening;
        let engine = AudioEngine::new(EngineConfig::new())?;
        let (handle, feed) = engine.feed(MIX_RATE, MIX_CHANNELS)?;
        handle.pause();
        handle.set_volume(volume);
        let heard = Arc::new(Heard::default());
        let halt = Arc::new(Halt {
            stopped: AtomicBool::new(false),
            wake,
        });
        let playing = handle.clone();
        let stopping = Arc::clone(&halt);
        let publishing = Arc::clone(&heard);
        let worker = Worker::spawn(RENDERER, halt, move || {
            Ok::<_, std::convert::Infallible>(move || {
                let hrtf = shipped_hrtf();
                if hrtf.is_none() {
                    notices.report(Notice::BinauralUnavailable);
                }
                Desk {
                    mixer: Mixer::new(hrtf),
                    feed,
                    handle: playing,
                    poses: PoseTrack::new(),
                    commands,
                    events,
                    halt: stopping,
                    heard: publishing,
                    meters,
                    notices,
                    playing: false,
                    position: 0,
                    lap: None,
                    chunk: vec![0.0; 2 * (CHUNK_QUANTA * GRID) as usize],
                }
                .run();
            })
        })?;
        Ok(Live {
            handle,
            heard,
            engine,
            _worker: worker,
        })
    }

    pub(crate) fn set_volume(&self, volume: f32) {
        self.handle.set_volume(volume);
    }

    pub(crate) fn audible_time(&self, lap: Option<Lap>) -> Option<f64> {
        let (end, consumed_at, queued_at) = self.heard.load()?;
        let consumed = self.handle.position().as_secs_f64() - consumed_at;
        let lag = (queued_at - consumed).max(0.0) + self.engine.output_latency().as_secs_f64();
        let mut heard = time_of_sample(end) - lag;
        if let Some(lap) = lap
            && heard < time_of_sample(lap.start)
        {
            heard += time_of_sample(lap.end - lap.start);
        }
        Some(heard.max(0.0))
    }
}

struct Halt {
    stopped: AtomicBool,
    wake: EventNotifier,
}

impl Stop for Halt {
    fn stop(&self) {
        self.stopped.store(true, Ordering::Release);
        if let Err(error) = self.wake.notify() {
            tracing::debug!(%error, "cannot wake the sound thread");
        }
    }
}

struct Desk {
    mixer: Mixer,
    feed: AudioFeed,
    handle: PlaybackHandle,
    poses: PoseTrack,
    commands: Receiver<Command>,
    events: EventFd,
    halt: Arc<Halt>,
    heard: Arc<Heard>,
    meters: Arc<MeterBank>,
    notices: Notices,
    playing: bool,
    position: u64,
    lap: Option<Lap>,
    chunk: Vec<f32>,
}

impl Desk {
    fn run(mut self) {
        loop {
            self.events.drain();
            while let Ok(command) = self.commands.try_recv() {
                self.apply(command);
            }
            if self.halt.stopped.load(Ordering::Acquire) {
                return;
            }
            if self.playing {
                if self.feed.queued() < LEAD {
                    if let Err(error) = self.render_chunk() {
                        tracing::warn!(%error, "sound output stopped");
                        self.report(Notice::Output(error.to_string()));
                        self.stop_playing();
                    }
                    continue;
                }
                if self.feed.watch_queued_below(LEAD) {
                    continue;
                }
            }
            if let Err(error) = self.wait() {
                tracing::warn!(%error, "sound thread cannot wait");
                return;
            }
        }
    }

    fn apply(&mut self, command: Command) {
        match command {
            Command::Arrange(arrangement) => self.mixer.set_arrangement(arrangement),
            Command::Media(path, media) => self.mixer.add_media(&path, media),
            Command::Hear(poses) => {
                self.poses.push(poses);
            }
            Command::Play(from) => {
                self.handle.resume();
                self.handle.flush();
                self.mixer.interrupt();
                self.position = from;
                self.playing = true;
                self.heard.invalidate();
            }
            Command::Pause => self.stop_playing(),
            Command::Seek(to) => {
                self.position = to;
                self.mixer.interrupt();
                if self.playing {
                    self.handle.flush();
                    self.heard.invalidate();
                }
            }
            Command::Loop(lap) => self.lap = lap,
        }
    }

    fn stop_playing(&mut self) {
        self.playing = false;
        self.handle.flush();
        self.handle.pause();
        self.meters.silence();
        self.heard.invalidate();
    }

    fn render_chunk(&mut self) -> rikka_audio::Result<()> {
        if let Some(lap) = self.lap
            && self.position >= lap.end
        {
            self.position = lap.start;
        }
        let mut end = (self.position / GRID + CHUNK_QUANTA) * GRID;
        if let Some(lap) = self.lap {
            end = end.min(lap.end);
        }
        let frames = (end - self.position) as usize;
        let Self {
            mixer,
            poses,
            chunk,
            feed,
            meters,
            position,
            ..
        } = self;
        let out = &mut chunk[..2 * frames];
        mixer.render(*position, poses, out);
        feed.write(out)?;
        meters.publish(mixer, frames);
        *position = match self.lap {
            Some(lap) if lap.end == end => lap.start,
            _ => end,
        };
        self.heard.store(
            self.position,
            self.handle.position().as_secs_f64(),
            self.feed.queued().as_secs_f64(),
        );
        Ok(())
    }

    #[cfg(unix)]
    fn wait(&self) -> std::io::Result<()> {
        match self.playing {
            true => self
                .events
                .poll_readable([self.feed.as_fd()], None)
                .map(drop),
            false => self.events.wait(),
        }
    }

    #[cfg(windows)]
    fn wait(&self) -> std::io::Result<()> {
        match self.playing {
            true => self
                .events
                .wait_signaled([self.feed.as_handle()], None)
                .map(drop),
            false => self.events.wait(),
        }
    }

    fn report(&self, notice: Notice) {
        self.notices.report(notice);
    }
}

#[derive(Default)]
struct Heard {
    sequence: AtomicU64,
    end: AtomicU64,
    consumed: AtomicU64,
    queued: AtomicU64,
}

impl Heard {
    const UNKNOWN: u64 = u64::MAX;

    fn store(&self, end: u64, consumed: f64, queued: f64) {
        let sequence = self.sequence.load(Ordering::Relaxed);
        self.sequence.store(sequence + 1, Ordering::Relaxed);
        fence(Ordering::Release);
        self.end.store(end, Ordering::Relaxed);
        self.consumed.store(consumed.to_bits(), Ordering::Relaxed);
        self.queued.store(queued.to_bits(), Ordering::Relaxed);
        self.sequence.store(sequence + 2, Ordering::Release);
    }

    fn invalidate(&self) {
        self.store(Self::UNKNOWN, 0.0, 0.0);
    }

    fn load(&self) -> Option<(u64, f64, f64)> {
        for _ in 0..SEQLOCK_ATTEMPTS {
            let before = self.sequence.load(Ordering::Acquire);
            if !before.is_multiple_of(2) {
                std::hint::spin_loop();
                continue;
            }
            let end = self.end.load(Ordering::Relaxed);
            let consumed = f64::from_bits(self.consumed.load(Ordering::Relaxed));
            let queued = f64::from_bits(self.queued.load(Ordering::Relaxed));
            fence(Ordering::Acquire);
            if self.sequence.load(Ordering::Relaxed) == before {
                return (before > 0 && end != Self::UNKNOWN).then_some((end, consumed, queued));
            }
        }
        None
    }
}
