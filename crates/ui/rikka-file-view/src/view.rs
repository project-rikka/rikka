use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use rikka_file_kind::{Kind, Media};
use rikka_ui::{Element, Revision, State, Styled, View};
use rikka_widgets::live_observed;

use crate::figure::Figure;
use crate::movie::Movie;
use crate::music::Music;
use crate::picture::Picture;
use crate::player::{Player, Ticker};
use crate::transport::{self, Playback};

/// Whether a movie or a sound plays as soon as it opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    Playing,
    Paused,
}

#[derive(Debug)]
enum Screen {
    Picture(Picture),
    Movie(Movie),
    Music(Music),
    Figure(Figure),
}

impl Screen {
    fn open(path: &Path, media: Media, start: Start) -> Option<Screen> {
        Some(match media.kind() {
            Kind::Picture => Screen::Picture(Picture::open(path, media)),
            Kind::Movie => Screen::Movie(Movie::open(path, start)),
            Kind::Sound => Screen::Music(Music::open(path, start)),
            Kind::Model => Screen::Figure(Figure::open(path, media.format.is_motion())),
            Kind::Text => return None,
        })
    }
}

/// One open picture, movie, sound or 3D model.
#[derive(Debug, State)]
pub struct FileView {
    #[untracked]
    screen: Screen,
    revision: Revision,
}

impl FileView {
    /// Opens the file `media` was probed from, or `None` for a kind that only reads as text.
    #[must_use]
    pub fn open(path: &Path, media: Media, start: Start) -> Option<FileView> {
        Screen::open(path, media, start).map(FileView::showing)
    }

    /// Draws an SVG document held in memory, such as one being edited.
    #[must_use]
    pub fn drawing(document: Arc<[u8]>) -> FileView {
        FileView::showing(Screen::Picture(Picture::drawing(document)))
    }

    fn showing(screen: Screen) -> FileView {
        FileView {
            screen,
            revision: Revision::new(),
        }
    }

    /// Begins reading the file. Call it once, in a handler that runs inside the view's scope.
    pub fn start(&mut self) {
        Ticker::stop_all();
        match &mut self.screen {
            Screen::Picture(picture) => picture.start(),
            Screen::Movie(movie) => movie.start(),
            Screen::Music(music) => music.start(),
            Screen::Figure(figure) => figure.start(),
        }
    }

    /// Reads the file again after it was rewritten or moved, keeping the zoom, camera and
    /// playback position. The old content stays until the new one is ready, except that a movie
    /// is black until its first frame.
    pub fn reload(&mut self, path: &Path, media: Media) {
        self.revision.changed();
        match (&mut self.screen, media.kind()) {
            (Screen::Picture(picture), Kind::Picture) => picture.reload(path, media),
            (Screen::Movie(movie), Kind::Movie) => movie.reload(path),
            (Screen::Music(music), Kind::Sound) => music.reload(path),
            (Screen::Figure(figure), Kind::Model) => {
                figure.reload(path, media.format.is_motion());
            }
            _ => {
                if let Some(screen) = Screen::open(path, media, Start::Paused) {
                    self.screen = screen;
                    self.start();
                }
            }
        }
    }

    /// Draws another state of the SVG document, keeping the zoom.
    pub fn redraw(&mut self, document: Arc<[u8]>) {
        self.revision.changed();
        match &mut self.screen {
            Screen::Picture(picture) => picture.redraw(document),
            _ => {
                self.screen = Screen::Picture(Picture::drawing(document));
                self.start();
            }
        }
    }

    /// The picture, movie, cover or model itself, growing into the room it gets.
    pub fn stage(&self) -> Element {
        self.revision.read();
        match &self.screen {
            Screen::Picture(picture) => picture.stage(),
            Screen::Movie(movie) => movie.stage(),
            Screen::Music(music) => music.stage(),
            Screen::Figure(figure) => figure.stage(),
        }
    }

    /// The transport row, for what plays.
    pub fn controls(&self) -> Option<Element> {
        self.revision.read();
        let player = self.player()?;
        Some(
            live_observed(move || transport::transport(Playback::of(&*player)))
                .fill_width()
                .build(),
        )
    }

    /// The compact readouts and tools of this kind of file, for a status row.
    pub fn detail(&self) -> Option<Element> {
        self.revision.read();
        match &self.screen {
            Screen::Picture(picture) => picture.detail(),
            Screen::Movie(movie) => Some(movie.detail()),
            Screen::Music(_) => None,
            Screen::Figure(figure) => figure.detail(),
        }
    }

    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.player().is_some_and(|player| player.is_playing())
    }

    pub fn pause(&mut self) {
        if let Some(player) = self.player().filter(|player| player.is_playing()) {
            player.play_pause();
        }
    }

    /// Plays what is paused and pauses what plays, inside the view's scope.
    pub fn play_pause(&mut self) {
        if let Some(player) = self.player() {
            player.play_pause();
        }
        if let Screen::Figure(figure) = &mut self.screen {
            figure.follow();
        }
    }

    pub(crate) fn seek(&self, position: Duration) {
        if let Some(player) = self.player() {
            player.seek(position);
        }
    }

    pub(crate) fn skip(&self, seconds: f32) {
        if let Some(player) = self.player() {
            player.skip(seconds);
        }
    }

    pub(crate) fn set_volume(&self, volume: f32) {
        if let Some(player) = self.player() {
            player.set_volume(volume);
        }
    }

    pub(crate) fn nudge_volume(&self, step: f32) {
        if let Some(player) = self.player() {
            player.nudge_volume(step);
        }
    }

    pub(crate) fn tick(&mut self) {
        self.on_figure(Figure::tick);
    }

    pub(crate) fn on_picture(&mut self, act: impl FnOnce(&mut Picture) -> bool) {
        if let Screen::Picture(picture) = &mut self.screen
            && act(picture)
        {
            self.revision.changed();
        }
    }

    pub(crate) fn on_figure(&mut self, act: impl FnOnce(&mut Figure) -> bool) {
        if let Screen::Figure(figure) = &mut self.screen
            && act(figure)
        {
            self.revision.changed();
        }
    }

    pub(crate) fn on_music(&mut self, act: impl FnOnce(&mut Music) -> bool) {
        if let Screen::Music(music) = &mut self.screen
            && act(music)
        {
            self.revision.changed();
        }
    }

    fn player(&self) -> Option<Rc<dyn Player>> {
        match &self.screen {
            Screen::Picture(_) => None,
            Screen::Movie(movie) => Some(movie.player()),
            Screen::Music(music) => Some(music.player()),
            Screen::Figure(figure) => figure.player(),
        }
    }
}
