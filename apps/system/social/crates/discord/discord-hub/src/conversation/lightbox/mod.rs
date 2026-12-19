use std::sync::Arc;

use discord_core::Picture;
use rikka_app::prelude::*;
use rikka_ui::{Action, Handler};
use social_lightbox::{PictureActions, copy_picture};

use crate::chat::Chat;
use crate::conversation::Media;
use crate::pictures;

pub const LOADED_AT: f32 = 2048.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Shot {
    pub url: String,
    pub name: String,
    pub full: Picture,
    pub preview: Option<Picture>,
    pub width: u32,
    pub height: u32,
    pub animated: bool,
    pub description: Option<String>,
}

impl Shot {
    pub fn actions(&self) -> PictureActions {
        let copied = self.full.clone();
        PictureActions {
            copy: Some(Handler::new(move || {
                let picture = copied.clone();
                copy_picture(
                    move || pictures::load(&picture, LOADED_AT).map_err(|error| error.to_string()),
                    Action::new(Media::show_notice),
                );
                skip_view();
            })),
            save: Some(self.saving()),
            link: Some(self.url.clone()),
        }
    }

    pub fn saving(&self) -> Handler<()> {
        let (url, name) = (self.url.clone(), self.name.clone());
        Handler::new(move |chat: &mut Chat| chat.save_as(&url, &name))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sender {
    pub name: String,
    pub avatar: Option<Picture>,
    pub at: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Album {
    pub sender: Arc<Sender>,
    pub shots: Arc<[Shot]>,
}

impl Album {
    pub fn new(sender: Sender, shots: Vec<Shot>) -> Album {
        Album {
            sender: Arc::new(sender),
            shots: shots.into(),
        }
    }

    pub fn opened_at(&self, url: &str) -> Gallery {
        Gallery {
            album: self.clone(),
            at: self
                .shots
                .iter()
                .position(|shot| shot.url == url)
                .unwrap_or_default(),
        }
    }

    pub fn shot(&self, url: &str) -> Option<&Shot> {
        self.shots.iter().find(|shot| shot.url == url)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Gallery {
    pub album: Album,
    pub at: usize,
}

impl Gallery {
    pub(crate) fn showing(&self, at: usize) -> Option<Gallery> {
        (at < self.album.shots.len()).then(|| Gallery {
            album: self.album.clone(),
            at,
        })
    }

    pub fn shot(&self) -> &Shot {
        &self.album.shots[self.at]
    }
}
