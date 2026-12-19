pub mod notify;
pub mod space;

use discord_core::{ChannelId, SpaceId};
use rikka_app::prelude::*;

pub use notify::level_label;
pub use space::APP_DIRECTORY;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Subject {
    Space(SpaceId),
    Folder(String),
    Channel(ChannelId),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub key: String,
    pub subject: Subject,
    pub anchor: Anchor,
}

#[derive(Debug, State)]
pub struct Menus {
    pub shown: Tracked<Option<Shown>>,
}

impl Menus {
    pub(crate) fn new() -> Menus {
        Menus {
            shown: Tracked::new(None),
        }
    }

    pub fn shown(&self) -> Option<&Shown> {
        self.shown.as_ref()
    }

    pub fn show(&mut self, shown: Shown) {
        self.shown.set(Some(shown));
    }

    pub fn close(&mut self) {
        self.shown.set(None);
    }
}
