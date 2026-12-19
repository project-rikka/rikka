pub mod pins;
pub mod threads;

use std::sync::Arc;

use discord_core::{Channel, Message, MessageId};
use rikka_app::prelude::*;
use rikka_emoji::Group;

use crate::conversation::forum;
use crate::conversation::lightbox::{Gallery, Shot};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Emoji,
    Stickers,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PickerTarget {
    Composer,
    Post,
    React(MessageId),
}

#[derive(Clone, Debug, PartialEq)]
pub enum OverlayAnchor {
    At(Point),
    Below(MessageId),
    Composer,
    Post,
}

impl OverlayAnchor {
    pub fn anchor(&self) -> Anchor {
        match self {
            OverlayAnchor::At(at) => Anchor::at(*at),
            OverlayAnchor::Below(message) => {
                Anchor::new(row_key(message), AnchorEdge::BelowEnd).offset(-Space::ROOMY.px(), 0.0)
            }
            OverlayAnchor::Composer => Anchor::new(
                crate::conversation::composer::EMOJI_BUTTON,
                AnchorEdge::AboveEnd,
            )
            .offset(0.0, -Space::SNUG.px()),
            OverlayAnchor::Post => Anchor::new(forum::EMOJI_BUTTON, AnchorEdge::BelowStart)
                .offset(0.0, Space::TIGHT.px()),
        }
    }
}

pub fn row_key(message: &MessageId) -> (&'static str, MessageId) {
    ("discord-row", *message)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shown {
    Menu {
        message: MessageId,
        anchor: OverlayAnchor,
        shift: bool,
        picture: Option<Shot>,
    },
    Picker {
        picker_target: PickerTarget,
        tab: Tab,
        anchor: OverlayAnchor,
    },
    Pins,
    Threads,
    Topic,
    NewThread {
        from: Option<MessageId>,
    },
    Viewer(Gallery),
    Delete(MessageId),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Listing<T> {
    Loading,
    Ready(Vec<T>),
    Failed(String),
}

#[derive(State)]
pub struct Overlay {
    #[untracked]
    menu_target: Option<(MessageId, bool)>,
    #[untracked]
    menu_picture: Option<Shot>,
    #[untracked]
    pub query: TextDocument,
    #[untracked]
    pub thread_name: TextDocument,
    pub shown: Tracked<Option<Shown>>,
    pub pins: Tracked<Listing<Arc<Message>>>,
    pub threads: Tracked<Listing<Channel>>,
    pub archived: Tracked<bool>,
    pub searched: Tracked<String>,
    pub creating: Tracked<bool>,
    #[untracked]
    pub(crate) recents_of: Option<String>,
    pub recents: Tracked<Vec<String>>,
    pub jumped: Tracked<Option<Group>>,
}

impl Overlay {
    pub(crate) fn new() -> Overlay {
        Overlay {
            menu_target: None,
            menu_picture: None,
            query: TextDocument::new(""),
            thread_name: TextDocument::new(""),
            shown: Tracked::new(None),
            pins: Tracked::new(Listing::Loading),
            threads: Tracked::new(Listing::Loading),
            archived: Tracked::new(false),
            searched: Tracked::new(String::new()),
            creating: Tracked::new(false),
            recents_of: None,
            recents: Tracked::new(Vec::new()),
            jumped: Tracked::new(None),
        }
    }

    pub fn shown(&self) -> Option<&Shown> {
        self.shown.as_ref()
    }

    pub fn recents(&self) -> &[String] {
        &self.recents
    }

    pub fn remember(&mut self, recents: Vec<String>) {
        self.recents.set(recents);
    }

    pub(crate) fn recents_of(&self) -> Option<&str> {
        self.recents_of.as_deref()
    }

    pub(crate) fn recall(&mut self, key: &str, recents: Vec<String>) {
        self.recents_of = Some(key.to_owned());
        self.recents.set(recents);
    }

    pub fn close(&mut self) {
        self.menu_target = None;
        self.menu_picture = None;
        if self.shown.is_some() {
            self.shown.set(None);
        }
        self.creating.set(false);
    }

    pub fn toggle(&mut self, shown: Shown) {
        match self.shown.as_ref() == Some(&shown) {
            true => self.close(),
            false => self.shown.set(Some(shown)),
        }
    }

    pub fn set_menu_target(&mut self, message: MessageId, shift: bool) {
        self.menu_target = Some((message, shift));
    }

    pub fn set_menu_picture(&mut self, picture: Shot) {
        self.menu_picture = Some(picture);
    }

    pub fn close_menu(&mut self) {
        if matches!(*self.shown, Some(Shown::Menu { .. })) {
            self.shown.set(None);
        }
    }

    pub fn open_menu_at(&mut self, at: Point) {
        let picture = self.menu_picture.take();
        let Some((message, shift)) = self.menu_target.take() else {
            return;
        };
        self.shown.set(Some(Shown::Menu {
            message,
            anchor: OverlayAnchor::At(at),
            shift,
            picture,
        }));
    }

    pub fn open_menu_below(&mut self, message: MessageId, shift: bool) {
        self.menu_picture = None;
        self.shown.set(Some(Shown::Menu {
            message,
            anchor: OverlayAnchor::Below(message),
            shift,
            picture: None,
        }));
    }

    pub fn open_picker(&mut self, picker_target: PickerTarget, tab: Tab) {
        let anchor = match (&picker_target, self.shown.as_ref()) {
            (PickerTarget::Composer, _) => OverlayAnchor::Composer,
            (PickerTarget::Post, _) => OverlayAnchor::Post,
            (PickerTarget::React(_), Some(Shown::Menu { anchor, .. })) => anchor.clone(),
            (PickerTarget::React(message), _) => OverlayAnchor::Below(*message),
        };
        self.query.clear();
        self.searched.set(String::new());
        self.jumped.set(None);
        self.shown.set(Some(Shown::Picker {
            picker_target,
            tab,
            anchor,
        }));
    }

    pub fn switch_tab(&mut self, tab: Tab) {
        self.jumped.set(None);
        if let Some(Shown::Picker { tab: shown, .. }) = self.shown.as_mut() {
            *shown = tab;
        }
    }

    pub fn searched(&mut self) {
        let query = self.query.text().trim().to_lowercase();
        self.jumped.set(None);
        self.searched.set(query);
    }

    pub fn search(&self) -> &str {
        &self.searched
    }

    pub fn jump(&mut self, group: Group) {
        self.jumped.set(Some(group));
    }

    pub fn jumped(&self) -> Option<Group> {
        *self.jumped
    }

    pub fn query(&self) -> &TextDocument {
        &self.query
    }

    pub fn open_gallery(&mut self, gallery: Gallery) {
        self.shown.set(Some(Shown::Viewer(gallery)));
    }

    pub fn gallery(&self) -> Option<&Gallery> {
        match self.shown.as_ref() {
            Some(Shown::Viewer(gallery)) => Some(gallery),
            _ => None,
        }
    }

    pub fn show_shot(&mut self, at: usize) {
        let shown = self.gallery().and_then(|gallery| gallery.showing(at));
        match shown {
            Some(gallery) if self.gallery() != Some(&gallery) => self.open_gallery(gallery),
            _ => skip_view(),
        }
    }

    pub fn ask_new_thread(&mut self, from: Option<MessageId>, name: &str) {
        self.thread_name.set_text(name);
        self.creating.set(false);
        self.shown.set(Some(Shown::NewThread { from }));
    }

    pub fn thread_name(&self) -> &TextDocument {
        &self.thread_name
    }

    pub fn creating(&self) -> bool {
        *self.creating
    }

    pub fn ask_delete(&mut self, message: MessageId) {
        self.shown.set(Some(Shown::Delete(message)));
    }

    pub fn pins(&self) -> &Listing<Arc<Message>> {
        &self.pins
    }

    pub fn threads(&self) -> &Listing<Channel> {
        &self.threads
    }

    pub fn archived(&self) -> bool {
        *self.archived
    }

    pub(crate) fn show_archived(&mut self, archived: bool) {
        self.archived.set(archived);
    }
}

impl std::fmt::Debug for Overlay {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Overlay")
            .field("shown", &*self.shown)
            .finish_non_exhaustive()
    }
}
