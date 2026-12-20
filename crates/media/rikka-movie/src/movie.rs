use rikka_sync::Mutex;
use rikka_types::Locator;
use std::sync::{Arc, Weak};
use std::thread;
use std::time::Duration;

use rikka_audio::PlaybackEvent;
use rikka_picture::{VideoController, VideoEvent, VideoState, VideoWatch};

use crate::error::Error;
use crate::voice::Voice;

const OPENER: &str = "rikka-movie-sound";
const CLOSER: &str = "rikka-movie-close";

type Listener = dyn Fn(MovieEvent) + Send + Sync;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MovieEvent {
    Changed,
    Progressed,
    Ended,
}

#[derive(Clone, Debug)]
pub enum Soundtrack {
    Opening,
    Open,
    Silent,
    Unplayable(Arc<Error>),
}

#[derive(Clone)]
pub struct Movie(Arc<Shared>);

struct Shared {
    sound: Locator,
    video: VideoController,
    playback: Mutex<Playback>,
    listener: Mutex<Option<Arc<Listener>>>,
    _watch: VideoWatch,
}

struct Playback {
    playing: bool,
    ended: bool,
    target: Option<Duration>,
    waiting: bool,
    sound: Sound,
    opening: u64,
    volume: f32,
    looping: bool,
    told: Told,
}

#[derive(Default)]
struct Told {
    running: Option<bool>,
    timing: Option<Timing>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Timing {
    Picture,
    Sound(u64),
}

enum Sound {
    Opening,
    Open(Box<Voice>),
    Silent,
    Unplayable(Arc<Error>),
}

impl Sound {
    fn voice(&self) -> Option<&Voice> {
        match self {
            Sound::Open(voice) => Some(voice),
            Sound::Opening | Sound::Silent | Sound::Unplayable(_) => None,
        }
    }

    fn live_voice(&self) -> Option<&Voice> {
        self.voice().filter(|voice| !voice.is_finished())
    }
}

impl Movie {
    #[must_use]
    pub fn open(locator: impl Into<Locator>) -> Movie {
        let locator = locator.into();
        Movie::with_soundtrack(locator.clone(), locator)
    }

    #[must_use]
    pub fn with_soundtrack(picture: impl Into<Locator>, sound: impl Into<Locator>) -> Movie {
        let sound = sound.into();
        let video = VideoController::open(picture);
        let shared = Arc::new_cyclic(|shared: &Weak<Shared>| {
            let heard = shared.clone();
            let watch = video.watch(move |event| {
                if let Some(shared) = heard.upgrade() {
                    shared.heard_picture(event);
                }
            });
            Shared {
                sound,
                video,
                playback: Mutex::new(Playback {
                    playing: false,
                    ended: false,
                    target: None,
                    waiting: false,
                    sound: Sound::Opening,
                    opening: 0,
                    volume: 1.0,
                    looping: false,
                    told: Told::default(),
                }),
                listener: Mutex::new(None),
                _watch: watch,
            }
        });
        let replaced = shared.reopen(&mut shared.playback.lock());
        drop(replaced);
        Movie(shared)
    }

    pub fn on_change(&self, listener: impl Fn(MovieEvent) + Send + Sync + 'static) {
        *self.0.listener.lock() = Some(Arc::new(listener));
    }

    #[must_use]
    pub fn video(&self) -> &VideoController {
        &self.0.video
    }

    pub fn play(&self) {
        let shared = &self.0;
        let mut playback = shared.playback.lock();
        let mut replaced = None;
        if playback.ended || shared.video.state() == VideoState::Ended {
            replaced = shared.move_to(&mut playback, Duration::ZERO);
        }
        playback.playing = true;
        shared.settle(&mut playback);
        drop(playback);
        drop(replaced);
        shared.tell(MovieEvent::Changed);
    }

    pub fn pause(&self) {
        let shared = &self.0;
        let mut playback = shared.playback.lock();
        let paused = std::mem::replace(&mut playback.playing, false);
        shared.settle(&mut playback);
        drop(playback);
        if paused {
            shared.tell(MovieEvent::Changed);
        }
    }

    pub fn seek(&self, at: Duration) {
        let shared = &self.0;
        let mut playback = shared.playback.lock();
        let at = clamp_to(at, shared.duration_in(&playback));
        if playback.target == Some(at) {
            return;
        }
        let replaced = shared.move_to(&mut playback, at);
        shared.settle(&mut playback);
        drop(playback);
        drop(replaced);
        shared.tell(MovieEvent::Changed);
    }

    pub fn set_volume(&self, volume: f32) {
        let shared = &self.0;
        let volume = volume.clamp(0.0, 1.0);
        let mut playback = shared.playback.lock();
        if playback.volume == volume {
            return;
        }
        playback.volume = volume;
        if let Some(voice) = playback.sound.voice() {
            voice.set_volume(volume);
        }
        drop(playback);
        shared.tell(MovieEvent::Changed);
    }

    pub fn set_looping(&self, looping: bool) {
        let shared = &self.0;
        let mut playback = shared.playback.lock();
        if playback.looping == looping {
            return;
        }
        playback.looping = looping;
        shared.video.set_looping(looping);
        if let Some(voice) = playback.sound.voice() {
            voice.set_looping(looping);
        }
        drop(playback);
        shared.tell(MovieEvent::Changed);
    }

    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.0.playback.lock().playing
    }

    #[must_use]
    pub fn is_ended(&self) -> bool {
        self.0.playback.lock().ended
    }

    #[must_use]
    pub fn is_buffering(&self) -> bool {
        let shared = &self.0;
        let playback = shared.playback.lock();
        !playback.ended
            && (playback.target.is_some()
                || playback.waiting
                || matches!(playback.sound, Sound::Opening)
                || shared.video.state() == VideoState::Opening
                || shared.video.is_seeking())
    }

    #[must_use]
    pub fn position(&self) -> Duration {
        self.0.position_in(&self.0.playback.lock())
    }

    #[must_use]
    pub fn duration(&self) -> Option<Duration> {
        self.0.duration_in(&self.0.playback.lock())
    }

    #[must_use]
    pub fn picture(&self) -> VideoState {
        self.0.video.state()
    }

    #[must_use]
    pub fn soundtrack(&self) -> Soundtrack {
        match &self.0.playback.lock().sound {
            Sound::Opening => Soundtrack::Opening,
            Sound::Open(_) => Soundtrack::Open,
            Sound::Silent => Soundtrack::Silent,
            Sound::Unplayable(error) => Soundtrack::Unplayable(Arc::clone(error)),
        }
    }

    #[must_use]
    pub fn volume(&self) -> f32 {
        self.0.playback.lock().volume
    }

    #[must_use]
    pub fn is_looping(&self) -> bool {
        self.0.playback.lock().looping
    }
}

impl Shared {
    fn tell(&self, event: MovieEvent) {
        let listener = self.listener.lock().clone();
        if let Some(listener) = listener {
            listener(event);
        }
    }

    fn heard_picture(&self, event: VideoEvent) {
        if event == VideoEvent::Progressed {
            self.tell(MovieEvent::Progressed);
            return;
        }
        let state = self.video.state();
        let mut told = MovieEvent::Changed;
        let mut playback = self.playback.lock();
        if playback.playing && matches!(state, VideoState::Ended | VideoState::Failed) {
            playback.playing = false;
            if state == VideoState::Ended {
                playback.ended = true;
                told = MovieEvent::Ended;
            }
        }
        self.settle(&mut playback);
        drop(playback);
        self.tell(told);
    }

    fn heard_sound(&self, opening: u64, event: PlaybackEvent) {
        if event == PlaybackEvent::Progressed {
            return;
        }
        let mut playback = self.playback.lock();
        if playback.opening != opening {
            return;
        }
        playback.waiting = event == PlaybackEvent::Waiting;
        self.settle(&mut playback);
        drop(playback);
        self.tell(MovieEvent::Changed);
    }

    fn settle(&self, playback: &mut Playback) {
        let picture_ready = self.video.state() != VideoState::Opening && !self.video.is_seeking();
        let (sound_ready, timing) = match &playback.sound {
            Sound::Open(voice) if voice.is_finished() => (true, Some(Timing::Picture)),
            Sound::Open(voice) => (voice.is_buffered(), Some(Timing::Sound(playback.opening))),
            Sound::Opening => (false, None),
            Sound::Silent | Sound::Unplayable(_) => (true, Some(Timing::Picture)),
        };
        let ready = picture_ready && sound_ready;
        if ready {
            playback.target = None;
        }
        if let Some(timing) = timing
            && playback.told.timing != Some(timing)
        {
            let clock = match timing {
                Timing::Sound(_) => playback.sound.voice().and_then(Voice::clock),
                Timing::Picture => None,
            };
            self.video.follow(clock);
            playback.told.timing = Some(timing);
        }
        let running = playback.playing && !playback.ended && ready;
        if let Some(voice) = playback.sound.live_voice() {
            match running {
                true => voice.play(),
                false => voice.pause(),
            }
        }
        if playback.told.running != Some(running) {
            match running {
                true => self.video.play(),
                false => self.video.pause(),
            }
            playback.told.running = Some(running);
        }
    }

    fn move_to(self: &Arc<Self>, playback: &mut Playback, at: Duration) -> Option<Sound> {
        playback.target = Some(at);
        playback.ended = false;
        playback.waiting = false;
        self.video.seek(at);
        match &playback.sound {
            Sound::Open(voice) if voice.is_finished() => Some(self.reopen(playback)),
            Sound::Open(voice) => {
                voice.seek(at);
                None
            }
            Sound::Opening | Sound::Silent | Sound::Unplayable(_) => None,
        }
    }

    fn reopen(self: &Arc<Self>, playback: &mut Playback) -> Sound {
        let replaced = std::mem::replace(&mut playback.sound, Sound::Opening);
        playback.opening += 1;
        let opening = playback.opening;
        let shared = Arc::downgrade(self);
        let sound = self.sound.clone();
        let started = thread::Builder::new()
            .name(OPENER.to_owned())
            .spawn(move || {
                let hearing = shared.clone();
                let opened = Voice::open(sound, move |event| {
                    if let Some(shared) = hearing.upgrade() {
                        shared.heard_sound(opening, event);
                    }
                });
                if let Some(shared) = shared.upgrade() {
                    shared.sounded(opening, opened);
                }
            });
        if let Err(source) = started {
            playback.sound = Sound::Unplayable(Arc::new(Error::NoThread {
                name: OPENER,
                source,
            }));
        }
        replaced
    }

    fn sounded(&self, opening: u64, opened: Result<Voice, Error>) {
        let mut playback = self.playback.lock();
        if playback.opening != opening {
            drop(playback);
            drop(opened);
            return;
        }
        playback.sound = match opened {
            Ok(voice) => {
                voice.set_volume(playback.volume);
                voice.set_looping(playback.looping);
                let at = self.position_in(&playback);
                if !at.is_zero() {
                    voice.seek(at);
                }
                Sound::Open(Box::new(voice))
            }
            Err(Error::Sound(rikka_audio::Error::Decode(
                rikka_audio_decode::Error::NoAudioTrack,
            ))) => Sound::Silent,
            Err(error) => Sound::Unplayable(Arc::new(error)),
        };
        self.settle(&mut playback);
        drop(playback);
        self.tell(MovieEvent::Changed);
    }

    fn duration_in(&self, playback: &Playback) -> Option<Duration> {
        self.video
            .duration()
            .or_else(|| playback.sound.voice().and_then(Voice::duration))
    }

    fn position_in(&self, playback: &Playback) -> Duration {
        let duration = self.duration_in(playback);
        let position = match (playback.ended, duration, playback.target) {
            (true, Some(duration), _) => duration,
            (_, _, Some(target)) => target,
            _ => match playback.sound.live_voice() {
                Some(voice) => voice.position(),
                None => self.video.position(),
            },
        };
        clamp_to(position, duration)
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        let sound = std::mem::replace(&mut self.playback.get_mut().sound, Sound::Opening);
        let Sound::Open(voice) = sound else {
            return;
        };
        let closing = thread::Builder::new()
            .name(CLOSER.to_owned())
            .spawn(move || drop(voice));
        if let Err(error) = closing {
            tracing::warn!("failed to close a movie's sound off its own threads: {error}");
        }
    }
}

fn clamp_to(position: Duration, duration: Option<Duration>) -> Duration {
    duration.map_or(position, |duration| position.min(duration))
}

impl std::fmt::Debug for Movie {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Movie")
            .field("sound", &self.0.sound)
            .field("video", &self.0.video)
            .finish_non_exhaustive()
    }
}
