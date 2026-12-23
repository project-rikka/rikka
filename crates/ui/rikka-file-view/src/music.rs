use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use rikka_audio::{PlayParams, Track};
use rikka_ui::{Element, MaterialSymbol, Observers, Styled, motion, spawn_blocking, tr};
use rikka_widgets::status_page;

use crate::badge::Badge;
use crate::player::Player;
use crate::sound::{Opened, Sound};
use crate::view::{FileView, Start};

#[derive(Debug)]
pub(crate) struct Music {
    path: PathBuf,
    carried: Carried,
    request: u64,
    tape: Rc<Tape>,
}

#[derive(Clone, Copy, Debug)]
struct Carried {
    start: Start,
    position: Duration,
    volume: f32,
}

impl Carried {
    fn from_track(track: &Track) -> Self {
        Self {
            start: match track.is_playing() {
                true => Start::Playing,
                false => Start::Paused,
            },
            position: track.position(),
            volume: track.volume(),
        }
    }

    fn resume(self, track: &mut Track) {
        track.set_volume(self.volume);
        if !self.position.is_zero() {
            track.seek(self.position);
        }
        if self.start == Start::Playing {
            track.play();
        }
    }
}

#[derive(Debug, Default)]
struct Tape {
    sound: RefCell<Sound>,
    seen: Arc<Observers>,
}

impl Music {
    pub(crate) fn open(path: &Path, start: Start) -> Self {
        Self {
            path: path.to_path_buf(),
            carried: Carried {
                start,
                position: Duration::ZERO,
                volume: 1.0,
            },
            request: 0,
            tape: Rc::default(),
        }
    }

    pub(crate) fn reload(&mut self, path: &Path) {
        self.path = path.to_path_buf();
        self.start();
    }

    pub(crate) fn start(&mut self) {
        self.request += 1;
        let request = self.request;
        let path = self.path.clone();
        spawn_blocking(
            move || Track::stream(&path, PlayParams::new().start_paused()),
            move |view: &mut FileView, opened: Opened| {
                view.on_music(|music| music.opened(request, opened));
            },
        );
    }

    fn opened(&mut self, request: u64, opened: Opened) -> bool {
        if request != self.request {
            return false;
        }
        motion::reshape();
        if let Some(track) = self.tape.sound.borrow().track() {
            self.carried = Carried::from_track(track);
        }
        let mut sound = Sound::from(opened);
        match sound.track_mut() {
            Some(track) => {
                let heard = Arc::clone(&self.tape.seen);
                track.on_change(move |_| heard.changed());
                self.carried.resume(track);
            }
            None => self.carried.start = Start::Paused,
        }
        self.tape.sound.replace(sound);
        self.tape.seen.changed();
        true
    }

    pub(crate) fn player(&self) -> Rc<dyn Player> {
        Rc::clone(&self.tape) as Rc<dyn Player>
    }

    pub(crate) fn stage(&self) -> Element {
        if let Sound::Unplayable(error) = &*self.tape.sound.borrow() {
            return motion::swap(
                "unplayable",
                status_page(
                    MaterialSymbol::VOLUME_OFF,
                    tr!(
                        "file-view.audio.unplayable",
                        reason = error.to_string().as_str()
                    ),
                )
                .grow(1.0),
            );
        }
        motion::swap(
            "playing",
            Element::new(Badge {
                resting: Some(MaterialSymbol::MUSIC_NOTE),
                player: self.player(),
            })
            .grow(1.0),
        )
    }
}

impl Player for Tape {
    fn volume(&self) -> Option<f32> {
        self.seen.read();
        self.sound.borrow().track().map(Track::volume)
    }

    fn set_volume(&self, volume: f32) {
        if let Some(track) = self.sound.borrow().track() {
            track.set_volume(volume);
        }
    }

    fn is_playing(&self) -> bool {
        self.seen.read();
        self.sound.borrow().track().is_some_and(Track::is_playing)
    }

    fn position(&self) -> Duration {
        self.seen.read();
        self.sound
            .borrow()
            .track()
            .map(Track::position)
            .unwrap_or_default()
    }

    fn duration(&self) -> Option<Duration> {
        self.seen.read();
        self.sound.borrow().track().and_then(Track::duration)
    }

    fn is_dead(&self) -> bool {
        self.seen.read();
        self.sound.borrow().track().is_none()
    }

    fn play_pause(&self) {
        if let Some(track) = self.sound.borrow_mut().track_mut() {
            match track.is_playing() {
                true => track.pause(),
                false => track.play(),
            }
        }
    }

    fn seek(&self, position: Duration) {
        if let Some(track) = self.sound.borrow().track() {
            track.seek(position);
        }
    }
}
