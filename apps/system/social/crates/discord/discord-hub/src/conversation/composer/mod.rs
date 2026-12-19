pub mod complete;
pub mod handling;
pub mod uploads;

use std::collections::HashMap;
use std::time::Instant;

use discord_core::{Abilities, Channel, ChannelKind, Emoji, MessageId};
use rikka_app::prelude::*;

use crate::conversation::Seat;
use crate::conversation::composer::uploads::Pending;

pub use complete::{Offers, Picked};

pub const EMOJI_BUTTON: &str = "discord-composer-emoji";

pub fn sendable(channel: &Channel) -> bool {
    match channel.kind {
        ChannelKind::Thread => {
            let open = channel.thread.as_ref().is_none_or(|thread| {
                !thread.locked || channel.abilities.contains(Abilities::MANAGE_MESSAGES)
            });
            open && (channel.abilities.contains(Abilities::SEND_IN_THREADS)
                || channel.abilities.contains(Abilities::SEND))
        }
        _ => channel.abilities.contains(Abilities::SEND),
    }
}

pub(crate) fn write_emoji(draft: &TextDocument, picked: &mut Vec<(String, Picked)>, emoji: &Emoji) {
    let display = match emoji.is_custom() {
        true => format!(":{}:", emoji.name),
        false => emoji.name.clone(),
    };
    draft.insert(&display);
    if emoji.is_custom() {
        remember(picked, display, Picked::Emoji(emoji.clone()));
    }
}

fn remember(picked: &mut Vec<(String, Picked)>, display: String, value: Picked) {
    picked.retain(|(known, _)| *known != display);
    picked.push((display, value));
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replying {
    pub message: MessageId,
    pub author: String,
    pub mention: bool,
}

#[derive(Default)]
struct SeatDraft {
    text: String,
    pub(crate) reply: Option<Replying>,
    pub(crate) uploads: Vec<Pending>,
    pub(crate) picked: Vec<(String, Picked)>,
}

#[derive(State)]
pub struct Composer {
    #[untracked]
    pub draft: TextDocument,
    #[untracked]
    pub edit_draft: TextDocument,
    #[untracked]
    drafts: HashMap<Seat, SeatDraft>,
    #[untracked]
    pub picked: Vec<(String, Picked)>,
    #[untracked]
    pub descriptions: HashMap<u64, TextDocument>,
    #[untracked]
    typed_at: Option<Instant>,
    #[untracked]
    pub sent_at: HashMap<Seat, Instant>,
    #[untracked]
    next_upload: u64,
    pub reply: Tracked<Option<Replying>>,
    pub editing: Tracked<Option<MessageId>>,
    pub uploads: Tracked<Vec<Pending>>,
    pub offers: Tracked<Option<Offers>>,
    pub refused: Tracked<Option<String>>,
    pub cooldown: Tracked<u32>,
}

impl Composer {
    pub(crate) fn new() -> Composer {
        Composer {
            draft: TextDocument::new(""),
            edit_draft: TextDocument::new(""),
            drafts: HashMap::new(),
            picked: Vec::new(),
            descriptions: HashMap::new(),
            typed_at: None,
            sent_at: HashMap::new(),
            next_upload: 0,
            reply: Tracked::new(None),
            editing: Tracked::new(None),
            uploads: Tracked::new(Vec::new()),
            offers: Tracked::new(None),
            refused: Tracked::new(None),
            cooldown: Tracked::new(0),
        }
    }

    pub fn draft(&self) -> &TextDocument {
        &self.draft
    }

    pub fn edit_draft(&self) -> &TextDocument {
        &self.edit_draft
    }

    pub fn reply(&self) -> Option<&Replying> {
        self.reply.as_ref()
    }

    pub fn editing(&self) -> Option<&MessageId> {
        self.editing.as_ref()
    }

    pub fn uploads(&self) -> &[Pending] {
        &self.uploads
    }

    pub fn offers(&self) -> Option<&Offers> {
        self.offers.as_ref()
    }

    pub fn refused(&self) -> Option<&str> {
        self.refused.as_deref()
    }

    pub fn cooldown(&self) -> u32 {
        *self.cooldown
    }

    pub fn cancel_reply(&mut self) {
        self.reply.set(None);
    }

    pub fn toggle_reply_mention(&mut self) {
        if let Some(reply) = self.reply.as_mut() {
            reply.mention = !reply.mention;
        }
    }

    pub(crate) fn cancel_edit(&mut self) {
        self.editing.set(None);
    }

    pub(crate) fn close_offers(&mut self) {
        self.offers.set(None);
    }

    pub(crate) fn step_offers(&mut self, down: bool) {
        if let Some(offers) = self.offers.as_mut() {
            offers.step(down);
        }
    }

    pub fn dismiss_refusal(&mut self) {
        self.refused.set(None);
    }

    pub fn remove_upload(&mut self, id: u64) {
        self.uploads.retain(|pending| pending.id != id);
        self.descriptions.remove(&id);
    }

    pub fn toggle_spoiler(&mut self, id: u64) {
        if let Some(pending) = self.uploads.iter_mut().find(|pending| pending.id == id) {
            pending.upload.spoiler = !pending.upload.spoiler;
        }
    }

    pub fn pick(&mut self, display: String, picked: Picked) {
        remember(&mut self.picked, display, picked);
    }

    pub fn picked(&self) -> &[(String, Picked)] {
        &self.picked
    }

    pub(super) fn take_uploads(&mut self) -> Vec<discord_core::Upload> {
        let uploads = std::mem::take(&mut *self.uploads);
        uploads
            .into_iter()
            .map(|pending| {
                let mut upload = pending.upload;
                upload.description = self
                    .descriptions
                    .remove(&pending.id)
                    .map(|display| display.text().trim().to_owned())
                    .filter(|display| !display.is_empty());
                upload
            })
            .collect()
    }

    fn admit(&mut self, admitted: Vec<Pending>, refused: Vec<String>) {
        for pending in &admitted {
            self.descriptions.insert(pending.id, TextDocument::new(""));
        }
        if !admitted.is_empty() {
            self.uploads.extend(admitted);
        }
        self.refused
            .set((!refused.is_empty()).then(|| refused.join("\n")));
    }

    pub(super) fn cleared(&mut self) {
        self.draft.clear();
        self.picked.clear();
        self.reply.set(None);
        self.offers.set(None);
        self.refused.set(None);
        self.typed_at = None;
    }

    pub fn leave(&mut self, from: Option<&Seat>, to: Option<&Seat>) {
        if let Some(from) = from {
            let saved = SeatDraft {
                text: self.draft.text(),
                reply: self.reply.take(),
                uploads: std::mem::take(&mut *self.uploads),
                picked: std::mem::take(&mut self.picked),
            };
            match saved.text.trim().is_empty() && saved.uploads.is_empty() && saved.reply.is_none()
            {
                true => self.drafts.remove(from),
                false => self.drafts.insert(from.clone(), saved),
            };
        }
        let restored = to.and_then(|to| self.drafts.remove(to)).unwrap_or_default();
        self.draft.set_text(restored.text);
        self.reply.set(restored.reply);
        self.uploads.set(restored.uploads);
        self.picked = restored.picked;
        self.editing.set(None);
        self.offers.set(None);
        self.refused.set(None);
        self.typed_at = None;
        self.cooldown.set(0);
    }
}

impl std::fmt::Debug for Composer {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Composer")
            .field("reply", &*self.reply)
            .field("editing", &*self.editing)
            .field("uploads", &self.uploads.len())
            .finish_non_exhaustive()
    }
}
