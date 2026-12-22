pub mod acting;
pub mod composer;
pub mod emoji;
pub mod forum;
pub mod header;
pub mod history;
pub mod lightbox;
pub mod list;
pub mod media;
pub mod overlay;
pub mod sending;
mod ticking;
pub mod time;

use std::collections::HashSet;

use discord_core::ChannelId;
use rikka_app::prelude::*;
use social_surface::Opener;

use crate::conversation::list::Reading;
use crate::conversation::sending::Outbox;

pub use composer::Composer;
pub use forum::Forum;
pub use media::Media;
pub use overlay::Overlay;

pub type Seat = (String, ChannelId);

pub const AREA: &str = "discord-conversation";

#[derive(State)]
pub struct Conversation {
    #[untracked]
    pub shown: Option<Seat>,
    #[untracked]
    pub loading: HashSet<Seat>,
    #[untracked]
    pub outbox: Outbox,
    #[untracked]
    ticks: u32,
    pub error_message: Tracked<Option<String>>,
    pub members_shown: Tracked<bool>,
    pub clock: Revision,
    #[state]
    pub composer: Composer,
    #[state]
    pub reading: Reading,
    #[state]
    pub overlay: Overlay,
    #[state]
    pub forum: Forum,
    #[state]
    pub media: Media,
}

impl Conversation {
    pub(crate) fn new(opener: Opener) -> Conversation {
        Conversation {
            shown: None,
            loading: HashSet::new(),
            outbox: Outbox::default(),
            ticks: 0,
            error_message: Tracked::new(None),
            members_shown: Tracked::new(true),
            clock: Revision::new(),
            composer: Composer::new(),
            reading: Reading::new(),
            overlay: Overlay::new(),
            forum: Forum::new(),
            media: Media::new(opener),
        }
    }

    pub fn composer(&self) -> &TextDocument {
        self.composer.draft()
    }

    pub fn composing(&self) -> &Composer {
        &self.composer
    }

    pub fn reading(&self) -> &Reading {
        &self.reading
    }

    pub fn overlay(&self) -> &Overlay {
        &self.overlay
    }

    pub fn forum(&self) -> &Forum {
        &self.forum
    }

    pub fn media(&self) -> &Media {
        &self.media
    }

    pub fn members_shown(&self) -> bool {
        *self.members_shown
    }

    pub fn toggle_members(&mut self) {
        let shown = !*self.members_shown;
        motion::reshape();
        self.members_shown.set(shown);
    }

    pub fn error_message(&self) -> Option<&str> {
        self.error_message.as_deref()
    }

    pub fn dismiss(&mut self) {
        self.error_message.set(None);
    }

    pub(crate) fn complain(&mut self, caption: impl Into<String>) {
        self.error_message.set(Some(caption.into()));
    }

    pub fn shown(&self) -> Option<&Seat> {
        self.shown.as_ref()
    }

    pub fn clock(&self) {
        self.clock.read();
    }

    pub fn show(&mut self, shown: Option<Seat>) -> bool {
        if self.shown == shown {
            return false;
        }
        self.composer.leave(self.shown.as_ref(), shown.as_ref());
        self.overlay.close();
        self.media.stop();
        self.error_message.set(None);
        self.shown = shown;
        true
    }
}

impl std::fmt::Debug for Conversation {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Conversation")
            .field("shown", &self.shown)
            .finish_non_exhaustive()
    }
}
