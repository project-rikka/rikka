use std::sync::Arc;

use pixiv_api::{Address, Illust, IllustId};
use pixiv_client::{Animation, Pages};
use rikka_app::prelude::*;
use social_lightbox::Picture;
use social_surface::pictures::fetching;

use crate::hub::Pixiv;
use crate::{desk, pictures};

const FRAME: &str = "pixiv-ugoira-frame";
const FACE: f32 = 36.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Viewing {
    pub(crate) illust: Arc<Illust>,
    pub(crate) index: usize,
}

#[derive(State)]
pub(crate) struct Viewer {
    viewing: Tracked<Option<Viewing>>,
    playing: Tracked<Option<IllustId>>,
    frame: Tracked<usize>,
    paused: Tracked<bool>,
    #[untracked]
    animation: Option<Arc<Animation>>,
}

impl Viewer {
    pub(crate) fn new() -> Viewer {
        Viewer {
            viewing: Tracked::new(None),
            playing: Tracked::new(None),
            frame: Tracked::new(0),
            paused: Tracked::new(false),
            animation: None,
        }
    }

    pub(crate) fn viewing(&self) -> Option<&Viewing> {
        self.viewing.as_ref()
    }

    pub(crate) fn open(&mut self, illust: Arc<Illust>, index: usize) {
        self.viewing.set(Some(Viewing { illust, index }));
    }

    pub(crate) fn close(&mut self) {
        if self.viewing.is_some() {
            self.viewing.set(None);
        }
    }

    pub(crate) fn show(&mut self, index: usize) {
        let Some(viewing) = self
            .viewing
            .as_ref()
            .filter(|viewing| viewing.index != index)
        else {
            skip_view();
            return;
        };
        let illust = Arc::clone(&viewing.illust);
        self.viewing.set(Some(Viewing { illust, index }));
    }

    pub(crate) fn frame_of(&self, id: IllustId) -> Option<usize> {
        (*self.playing == Some(id)).then_some(*self.frame)
    }

    pub(crate) fn is_paused(&self) -> bool {
        *self.paused
    }

    pub(crate) fn play(&mut self, id: IllustId, animation: Arc<Animation>) {
        if *self.playing == Some(id) {
            return;
        }
        self.animation = Some(animation);
        self.playing.set(Some(id));
        self.frame.set(0);
        self.paused.set(false);
        self.schedule();
    }

    pub(crate) fn toggle_pause(&mut self) {
        let paused = !*self.paused;
        self.paused.set(paused);
        match paused {
            true => cancel(FRAME),
            false => self.schedule(),
        }
    }

    pub(crate) fn stop(&mut self) {
        cancel(FRAME);
        self.animation = None;
        if self.playing.is_some() {
            self.playing.set(None);
        }
    }

    fn schedule(&mut self) {
        let Some(animation) = &self.animation else {
            return;
        };
        let Some(still) = animation.frames.get(*self.frame) else {
            return;
        };
        after_keyed(FRAME, still.delay, |viewer: &mut Viewer| viewer.advance());
    }

    fn advance(&mut self) {
        let Some(count) = self
            .animation
            .as_ref()
            .map(|animation| animation.frames.len())
        else {
            return;
        };
        if count == 0 || *self.paused {
            return;
        }
        self.frame.set((*self.frame + 1) % count);
        self.schedule();
    }
}

impl std::fmt::Debug for Viewer {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Viewer")
            .field("playing", &*self.playing)
            .finish_non_exhaustive()
    }
}

pub(crate) fn lightbox(pixiv: &Pixiv) -> Element {
    let Some(viewing) = pixiv.here().viewer.viewing() else {
        return Element::empty();
    };
    let illust = Arc::clone(&viewing.illust);
    let index = viewing.index;
    let Some(page) = illust.pages.get(index) else {
        return Element::empty();
    };
    let Some(full) = page.best() else {
        return Element::empty();
    };
    let picture = Picture::new(full, fetching(full)).preview(
        page.shown()
            .filter(|shown| *shown != full)
            .and_then(pictures::fetched),
    );
    let picture = match index {
        0 => picture.stated(illust.width, illust.height),
        _ => picture,
    };
    let user = &illust.user;
    let pages = Arc::clone(&illust);
    let saved = Arc::clone(&illust);
    social_lightbox::lightbox(picture)
        .album(index, illust.pages.len())
        .thumbnails(move |at| {
            pages.pages[at]
                .thumbnail()
                .and_then(pictures::fetched)
                .map(ImageSource::from)
        })
        .header(
            pictures::face(user.avatar.as_deref(), &user.name, FACE),
            illust.title.clone(),
            user.name.clone(),
        )
        .link(Address::Illust(illust.id).url())
        .notice(desk::toast_banner(pixiv))
        .on_show(|viewer: &mut Viewer, at: usize| viewer.show(at))
        .on_save(move |pixiv: &mut Pixiv| pixiv.save(Arc::clone(&saved), Pages::One(index)))
        .on_close(|viewer: &mut Viewer| viewer.close())
        .on_failure(|pixiv: &mut Pixiv, message: String| pixiv.show_toast(message))
        .build()
}
