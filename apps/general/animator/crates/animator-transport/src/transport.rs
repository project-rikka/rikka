use std::cell::{Cell, OnceCell, RefCell};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use animator_cast::{Clock, SharedClock, Span, frame_of, time_of, with_clock};
use animator_sound::{Arrangement, Poses, TrackId};
use rikka_sync::Mutex;
use rikka_ui::{Observers, Watchers};
use rikka_waveform::{Waveform, Waveforms};
use rikka_worker::EventFd;

use crate::live::{Command, Lap, Line, Live, Opening};
use crate::media::{Decoded, MediaCache};
use crate::meter::{Meter, MeterBank};
use crate::mixer::sample_of;
use crate::notice::{Notice, NoticeCallback, Notices};

const DRIFT: f64 = 0.05;
const SYNC_GRACE: Duration = Duration::from_millis(250);
const LAP: f32 = 0.5;
const HISTORY_BUDGET: usize = 512 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaybackState {
    Running,
    Ended,
}

#[derive(Clone, Default)]
pub struct Transport(Rc<Inner>);

struct Inner {
    clock: SharedClock,
    sync_after: Cell<Instant>,
    last: Cell<f32>,
    position: Observers,
    state: Observers,
    arrangement: RefCell<Arc<Arrangement>>,
    held: RefCell<BTreeSet<PathBuf>>,
    sent: Arc<Mutex<BTreeSet<PathBuf>>>,
    line: Option<Line>,
    opening: RefCell<Option<(Receiver<Command>, EventFd)>>,
    live: RefCell<Option<Live>>,
    live_failed: Cell<bool>,
    media: OnceCell<Option<MediaCache>>,
    meters: Arc<MeterBank>,
    monitor: Cell<f32>,
    waveforms: OnceCell<Option<Waveforms>>,
    waves: Watchers,
    notices: Notices,
}

impl Default for Inner {
    fn default() -> Self {
        let (commands, receiver) = mpsc::channel();
        let (line, opening) = match rikka_worker::event_fd() {
            Ok((wake, events)) => (
                Some(Line {
                    commands,
                    wake,
                    open: Arc::new(AtomicBool::new(false)),
                }),
                Some((receiver, events)),
            ),
            Err(error) => {
                tracing::warn!(%error, "sound playback unavailable");
                (None, None)
            }
        };
        Self {
            clock: SharedClock::default(),
            sync_after: Cell::new(Instant::now()),
            last: Cell::new(0.0),
            position: Observers::new(),
            state: Observers::new(),
            arrangement: RefCell::default(),
            held: RefCell::default(),
            sent: Arc::default(),
            line,
            opening: RefCell::new(opening),
            live: RefCell::new(None),
            live_failed: Cell::new(false),
            media: OnceCell::new(),
            meters: Arc::default(),
            monitor: Cell::new(1.0),
            waveforms: OnceCell::new(),
            waves: Watchers::new(),
            notices: Notices::default(),
        }
    }
}

#[derive(Clone)]
pub struct Ears(Line);

impl Ears {
    pub fn hear(&self, poses: Poses) {
        if self.0.open.load(Ordering::Acquire) {
            self.0.send(Command::Hear(poses));
        }
    }
}

impl std::fmt::Debug for Ears {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Ears").finish_non_exhaustive()
    }
}

impl Transport {
    pub fn clock(&self) -> SharedClock {
        Arc::clone(&self.0.clock)
    }

    fn with_clock<R>(&self, use_clock: impl FnOnce(&mut Clock) -> R) -> R {
        with_clock(&self.0.clock, use_clock)
    }

    pub fn time(&self) -> f32 {
        self.0.position.read();
        self.with_clock(|clock| clock.time(Instant::now()))
    }

    pub fn frame(&self) -> u32 {
        frame_of(self.time())
    }

    pub fn last_frame(&self) -> u32 {
        frame_of(self.length())
    }

    pub fn is_playing(&self) -> bool {
        self.0.state.read();
        self.with_clock(|clock| clock.is_running())
    }

    pub fn length(&self) -> f32 {
        self.0.state.read();
        self.with_clock(|clock| clock.length())
    }

    pub fn repeats(&self) -> bool {
        self.0.state.read();
        self.with_clock(|clock| clock.repeats())
    }

    pub fn notify_with(&self, callback: NoticeCallback) {
        self.0.notices.set(callback);
    }

    pub fn arrangement(&self) -> Arc<Arrangement> {
        Arc::clone(&self.0.arrangement.borrow())
    }

    pub fn set_arrangement(&self, arrangement: Arc<Arrangement>) {
        if Arc::ptr_eq(&self.0.arrangement.borrow(), &arrangement) {
            return;
        }
        *self.0.arrangement.borrow_mut() = Arc::clone(&arrangement);
        self.keep_media();
        if !arrangement.is_empty() {
            self.open_live();
        }
        if self.0.live.borrow().is_none() {
            return;
        }
        let media = self.media();
        let used = arrangement.media();
        let mut sent = self.0.sent.lock();
        if let Some(media) = media {
            for path in &used {
                if sent.contains(*path) {
                    continue;
                }
                if let Decoded::Ready(decoded) = media.decoded(path) {
                    self.send(Command::Media(path.to_path_buf(), decoded));
                    sent.insert(path.to_path_buf());
                }
            }
        }
        sent.retain(|path| used.contains(path.as_path()));
        self.send(Command::Arrange(Arc::clone(&arrangement)));
    }

    pub fn hold_media(&self, held: BTreeSet<PathBuf>) {
        if *self.0.held.borrow() == held {
            return;
        }
        *self.0.held.borrow_mut() = held;
        self.keep_media();
    }

    fn keep_media(&self) {
        if let Some(media) = self.media() {
            let arrangement = self.0.arrangement.borrow();
            media.keep(&arrangement.media(), &self.0.held.borrow());
        }
    }

    pub fn media(&self) -> Option<MediaCache> {
        self.0
            .media
            .get_or_init(|| {
                let media = MediaCache::new(HISTORY_BUDGET)
                    .inspect_err(|error| tracing::warn!(%error, "sound decoding unavailable"))
                    .ok()?;
                let line = self.0.line.clone();
                let sent = Arc::clone(&self.0.sent);
                let notices = self.0.notices.clone();
                media.on_arrival(Arc::new(move |path, decoded| match decoded {
                    Decoded::Ready(decoded) => {
                        let Some(line) = line
                            .as_ref()
                            .filter(|line| line.open.load(Ordering::Acquire))
                        else {
                            return;
                        };
                        let mut sent = sent.lock();
                        if sent.insert(path.to_path_buf()) {
                            line.send(Command::Media(path.to_path_buf(), Arc::clone(decoded)));
                        }
                    }
                    Decoded::Failed(reason) => notices.report(Notice::Undecodable {
                        path: path.to_path_buf(),
                        reason: reason.to_string(),
                    }),
                    Decoded::Pending => {}
                }));
                Some(media)
            })
            .clone()
    }

    pub fn ears(&self) -> Option<Ears> {
        self.0.line.clone().map(Ears)
    }

    pub fn meter(&self, track: TrackId) -> Meter {
        Meter::track(&self.0.meters, track)
    }

    pub fn master_meter(&self) -> Meter {
        Meter::master(&self.0.meters)
    }

    pub fn monitor_volume(&self) -> f32 {
        self.0.state.read();
        self.0.monitor.get()
    }

    pub fn set_monitor_volume(&self, volume: f32) {
        let volume = volume.clamp(0.0, 1.0);
        if self.0.monitor.replace(volume) == volume {
            return;
        }
        if let Some(live) = self.0.live.borrow().as_ref() {
            live.set_volume(volume);
        }
        self.0.state.changed();
    }

    pub fn waveform(&self, path: &Path) -> Option<Waveform> {
        self.0.waves.watch_current();
        self.0
            .waveforms
            .get_or_init(|| {
                let cache = rikka_dirs::Paths::resolve()
                    .inspect_err(|error| tracing::debug!(%error, "waveform cache unavailable"))
                    .ok()
                    .map(|paths| paths.cache_dir().join("animator").join("waveforms"));
                let waveforms = Waveforms::new(cache)
                    .inspect_err(|error| tracing::warn!(%error, "waveforms unavailable"))
                    .ok()?;
                let repainting = self.0.waves.clone();
                waveforms.on_change(move || repainting.repaint());
                Some(waveforms)
            })
            .as_ref()
            .map(|waveforms| waveforms.waveform(path))
    }

    pub fn play(&self) {
        let now = Instant::now();
        let started = self.with_clock(|clock| {
            clock.run(now);
            clock.is_running().then(|| clock.time(now))
        });
        let Some(time) = started else {
            return;
        };
        self.send(Command::Loop(self.lap()));
        self.send(Command::Play(sample_of(f64::from(time))));
        self.mark_seek(time);
        self.0.state.changed();
    }

    pub fn pause(&self) {
        let now = Instant::now();
        let time = self.with_clock(|clock| {
            clock.stop(now);
            clock.time(now)
        });
        self.send(Command::Pause);
        self.mark_seek(time);
        self.0.state.changed();
    }

    pub fn toggle(&self) {
        match self.with_clock(|clock| clock.is_running()) {
            true => self.pause(),
            false => self.play(),
        }
    }

    pub fn seek(&self, time: f32) {
        let now = Instant::now();
        let time = self.with_clock(|clock| {
            clock.seek(time, now);
            clock.time(now)
        });
        self.send(Command::Seek(sample_of(f64::from(time))));
        self.mark_seek(time);
    }

    pub fn seek_frame(&self, frame: u32) {
        self.seek(time_of(frame));
    }

    pub fn step(&self, frames: i64) {
        if self.with_clock(|clock| clock.is_running()) {
            self.pause();
        }
        let frame = (i64::from(self.frame()) + frames).clamp(0, i64::from(u32::MAX));
        self.seek_frame(frame as u32);
    }

    pub fn set_length(&self, length: f32) {
        let now = Instant::now();
        let changed = self.with_clock(|clock| {
            if clock.length() == length.max(0.0) {
                return false;
            }
            clock.set_length(length, now);
            if clock.has_ended(now) {
                clock.stop(now);
            }
            true
        });
        if changed {
            self.send(Command::Loop(self.lap()));
            self.0.state.changed();
            self.0.position.changed();
        }
    }

    pub fn set_repeat(&self, repeat: bool) {
        let changed = self.with_clock(|clock| {
            if clock.repeats() == repeat {
                return false;
            }
            clock.set_repeat(repeat, Instant::now());
            true
        });
        if changed {
            self.send(Command::Loop(self.lap()));
            self.0.state.changed();
        }
    }

    pub fn sync(&self) -> PlaybackState {
        let now = Instant::now();
        let state = self.with_clock(|clock| {
            if !clock.is_running() {
                return ClockState::Stopped;
            }
            if clock.has_ended(now) {
                clock.stop(now);
                return ClockState::Ended;
            }
            ClockState::Running(clock.time(now))
        });
        let time = match state {
            ClockState::Stopped => return PlaybackState::Ended,
            ClockState::Ended => {
                self.send(Command::Pause);
                self.0.state.changed();
                self.0.position.changed();
                return PlaybackState::Ended;
            }
            ClockState::Running(time) => time,
        };
        if time + LAP < self.0.last.replace(time) {
            self.0.sync_after.set(now + SYNC_GRACE);
            return PlaybackState::Running;
        }
        if now < self.0.sync_after.get() || self.0.arrangement.borrow().is_empty() {
            return PlaybackState::Running;
        }
        let audible = self
            .0
            .live
            .borrow()
            .as_ref()
            .and_then(|live| live.audible_time(self.lap()));
        if let Some(audible) = audible
            && (audible - f64::from(time)).abs() > DRIFT
        {
            self.with_clock(|clock| clock.seek(audible as f32, now));
        }
        PlaybackState::Running
    }

    fn lap(&self) -> Option<Lap> {
        self.with_clock(|clock| {
            let (start, end) = clock.lap();
            let lap = Lap {
                start: sample_of(f64::from(start)),
                end: sample_of(f64::from(end)),
            };
            (clock.repeats() && lap.end > lap.start).then_some(lap)
        })
    }

    pub fn span(&self) -> Span {
        self.0.state.read();
        self.with_clock(|clock| clock.span())
    }

    pub fn set_span(&self, span: Span) {
        let changed = self.with_clock(|clock| {
            if clock.span() == span {
                return false;
            }
            clock.set_span(span, Instant::now());
            true
        });
        if changed {
            self.send(Command::Loop(self.lap()));
            self.0.state.changed();
        }
    }

    fn send(&self, command: Command) {
        if self.0.live.borrow().is_none() {
            return;
        }
        if let Some(line) = &self.0.line {
            line.send(command);
        }
    }

    fn open_live(&self) {
        if self.0.live.borrow().is_some() || self.0.live_failed.get() {
            return;
        }
        let (Some(line), Some((commands, events))) =
            (&self.0.line, self.0.opening.borrow_mut().take())
        else {
            return;
        };
        let opened = Live::start(Opening {
            commands,
            events,
            wake: line.wake.clone(),
            meters: Arc::clone(&self.0.meters),
            notices: self.0.notices.clone(),
            volume: self.0.monitor.get(),
        });
        match opened {
            Ok(live) => {
                *self.0.live.borrow_mut() = Some(live);
                line.open.store(true, Ordering::Release);
                self.send(Command::Loop(self.lap()));
                let now = Instant::now();
                let running = self.with_clock(|clock| clock.is_running().then(|| clock.time(now)));
                if let Some(time) = running {
                    self.send(Command::Play(sample_of(f64::from(time))));
                }
            }
            Err(error) => {
                tracing::warn!(%error, "sound playback unavailable");
                self.0.live_failed.set(true);
                self.0.notices.report(Notice::Output(error.to_string()));
            }
        }
    }

    fn mark_seek(&self, time: f32) {
        self.0.last.set(time);
        self.0.sync_after.set(Instant::now() + SYNC_GRACE);
        self.0.position.changed();
    }
}

enum ClockState {
    Stopped,
    Ended,
    Running(f32),
}

impl PartialEq for Transport {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl std::fmt::Debug for Transport {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Transport")
            .field("tracks", &self.0.arrangement.borrow().tracks().len())
            .field("live", &self.0.live.borrow().is_some())
            .finish_non_exhaustive()
    }
}
