use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use rikka_movie::{MovieEvent, Soundtrack};
use rikka_ui::{Color, Element, Label, Observers, Styled, VideoState, View, palette, tr};
use rikka_widgets::{ImageFit, column, container, live_observed, video};

use crate::badge::Badge;
use crate::player::Player;
use crate::readout::readout;
use crate::view::Start;

#[derive(Clone, Debug)]
pub(crate) struct Movie {
    movie: rikka_movie::Movie,
    start: Start,
    seen: Arc<Observers>,
    shape: Arc<Observers>,
}

impl Movie {
    pub(crate) fn open(path: &Path, start: Start) -> Self {
        let movie = rikka_movie::Movie::open(path);
        let seen = Arc::new(Observers::new());
        let shape = Arc::new(Observers::new());
        let (heard, reshaped) = (Arc::clone(&seen), Arc::clone(&shape));
        movie.on_change(move |event| {
            heard.changed();
            if event == MovieEvent::Changed {
                reshaped.changed();
            }
        });
        Self {
            movie,
            start,
            seen,
            shape,
        }
    }

    pub(crate) fn start(&self) {
        if self.start == Start::Playing {
            self.movie.play();
        }
    }

    pub(crate) fn reload(&mut self, path: &Path) {
        let start = match self.movie.is_playing() {
            true => Start::Playing,
            false => Start::Paused,
        };
        let reopened = Self::open(path, start);
        reopened.movie.set_volume(self.movie.volume());
        reopened.movie.seek(self.movie.position());
        reopened.start();
        *self = reopened;
    }

    pub(crate) fn player(&self) -> Rc<dyn Player> {
        Rc::new(self.clone())
    }

    pub(crate) fn stage(&self) -> Element {
        let movie = self.clone();
        let picture = live_observed(move || {
            movie.shape.read();
            video(movie.movie.video()).fit(ImageFit::Contain).fill()
        });
        column! {
            container(picture.fill())
                .background(Color::BLACK)
                .grow(1.0);
            Element::new(Badge {
                resting: None,
                player: self.player(),
            })
            .position(0.0, 0.0)
            .fill();
        }
        .grow(1.0)
        .build()
    }

    pub(crate) fn detail(&self) -> Element {
        let movie = self.clone();
        live_observed(move || {
            movie
                .trouble()
                .map(|error| readout(error, palette().danger))
        })
        .build()
    }

    fn trouble(&self) -> Option<Label> {
        self.is_dead().then(|| {
            self.movie
                .video()
                .error()
                .map_or_else(|| tr!("file-view.video.undecodable"), Label::from)
        })
    }
}

impl Player for Movie {
    fn volume(&self) -> Option<f32> {
        self.seen.read();
        matches!(self.movie.soundtrack(), Soundtrack::Open).then(|| self.movie.volume())
    }

    fn set_volume(&self, volume: f32) {
        self.movie.set_volume(volume);
    }

    fn is_playing(&self) -> bool {
        self.seen.read();
        self.movie.is_playing()
    }

    fn position(&self) -> Duration {
        self.seen.read();
        self.movie.position()
    }

    fn duration(&self) -> Option<Duration> {
        self.seen.read();
        self.movie.duration()
    }

    fn is_dead(&self) -> bool {
        self.seen.read();
        self.movie.picture() == VideoState::Failed
    }

    fn play_pause(&self) {
        match self.movie.is_playing() {
            true => self.movie.pause(),
            false => self.movie.play(),
        }
    }

    fn seek(&self, position: Duration) {
        self.movie.seek(position);
    }
}
