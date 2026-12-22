use std::cmp::Ordering;
use std::collections::BTreeMap;

use crate::contents::{Contents, Entry};
use crate::error::Error;
use crate::events::{Detail, Event};
use crate::keys::Keys;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub sequence: String,
    pub message_id: String,
    pub sender: String,
    pub sent_at_ms: Option<i64>,
    pub body: Body,
    pub reactions: Vec<Reaction>,
    pub edited: bool,
    pub verified: Option<bool>,
    pub key_version: Option<String>,
    pub contents_version: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Body {
    Contents(Contents),
    Locked,
    Unreadable,
    Deleted,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reaction {
    pub emoji: String,
    pub senders: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Amendment {
    React {
        sender: String,
        emoji: String,
        adding: bool,
    },
    Edit {
        sender: String,
        text: String,
        verified: Option<bool>,
    },
    Delete,
}

#[derive(Clone, Debug, Default)]
pub struct Thread {
    messages: Vec<Message>,
    reads: BTreeMap<String, String>,
    waiting: Vec<(String, Amendment)>,
    locked: Vec<Event>,
}

#[must_use]
pub fn compare_sequences(left: &str, right: &str) -> Ordering {
    match (left.parse::<u64>(), right.parse::<u64>()) {
        (Ok(left), Ok(right)) => left.cmp(&right),
        _ => left.len().cmp(&right.len()).then_with(|| left.cmp(right)),
    }
}

impl Reaction {
    fn apply(reactions: &mut Vec<Reaction>, sender: &str, emoji: &str, adding: bool) {
        let position = reactions
            .iter()
            .position(|reaction| reaction.emoji == emoji);
        match (position, adding) {
            (Some(index), true) => {
                if !reactions[index].senders.iter().any(|known| known == sender) {
                    reactions[index].senders.push(sender.to_owned());
                }
            }
            (None, true) => reactions.push(Reaction {
                emoji: emoji.to_owned(),
                senders: vec![sender.to_owned()],
            }),
            (Some(index), false) => {
                reactions[index].senders.retain(|known| known != sender);
                if reactions[index].senders.is_empty() {
                    reactions.remove(index);
                }
            }
            (None, false) => {}
        }
    }
}

impl Message {
    fn amend(&mut self, amendment: &Amendment) {
        match amendment {
            Amendment::React {
                sender,
                emoji,
                adding,
            } => Reaction::apply(&mut self.reactions, sender, emoji, *adding),
            Amendment::Edit {
                sender,
                text,
                verified,
            } => {
                if *sender == self.sender
                    && let Body::Contents(contents) = &mut self.body
                {
                    contents.text.clone_from(text);
                    self.edited = true;
                    if *verified == Some(false) {
                        self.verified = Some(false);
                    }
                }
            }
            Amendment::Delete => {
                self.body = Body::Deleted;
                self.reactions.clear();
            }
        }
    }
}

impl Thread {
    #[must_use]
    pub fn new() -> Thread {
        Thread::default()
    }

    #[must_use]
    pub fn messages(&self) -> &[Message] {
        &self.messages
    }

    #[must_use]
    pub fn last(&self) -> Option<&Message> {
        self.messages
            .iter()
            .rev()
            .find(|message| !matches!(message.body, Body::Deleted))
    }

    #[must_use]
    pub fn oldest_sequence(&self) -> Option<&str> {
        self.messages
            .first()
            .map(|message| message.sequence.as_str())
    }

    #[must_use]
    pub fn newest_sequence(&self) -> Option<&str> {
        self.messages
            .last()
            .map(|message| message.sequence.as_str())
    }

    #[must_use]
    pub fn read_until(&self, user: &str) -> Option<&str> {
        self.reads.get(user).map(String::as_str)
    }

    #[must_use]
    pub fn unread_for(&self, user: &str) -> usize {
        let seen = self.read_until(user);
        self.messages
            .iter()
            .filter(|message| message.sender != user && !matches!(message.body, Body::Deleted))
            .filter(|message| {
                seen.is_none_or(|seen| compare_sequences(&message.sequence, seen).is_gt())
            })
            .count()
    }

    pub fn absorb(&mut self, keys: &Keys, event: &Event, signer: Option<&[u8]>) -> bool {
        match &event.detail {
            Detail::Message(_) => match keys.open(event, signer) {
                Ok(opened) => self.entry(event, opened.entry, opened.verified),
                Err(Error::MissingKey(_)) => {
                    if !self
                        .locked
                        .iter()
                        .any(|locked| locked.sequence == event.sequence)
                    {
                        self.locked.push(event.clone());
                    }
                    self.insert(event, Body::Locked, None)
                }
                Err(error) => {
                    tracing::debug!("failed to open a chat message: {error}");
                    self.insert(event, Body::Unreadable, None)
                }
            },
            Detail::Delete { sequences } => {
                let mut changed = false;
                for sequence in sequences {
                    changed |= self.amend(sequence, Amendment::Delete);
                }
                changed
            }
            Detail::Read { until, .. } => self.read(&event.sender, until),
            _ => false,
        }
    }

    pub fn reopen(&mut self, keys: &Keys, signer: impl Fn(&str) -> Option<Vec<u8>>) -> bool {
        let locked = std::mem::take(&mut self.locked);
        let mut changed = false;
        for event in locked {
            let key = signer(&event.sender);
            changed |= self.absorb(keys, &event, key.as_deref());
        }
        changed
    }

    pub fn read(&mut self, user: &str, until: &str) -> bool {
        if until.is_empty() {
            return false;
        }
        let newer = self
            .reads
            .get(user)
            .is_none_or(|known| compare_sequences(until, known).is_gt());
        if newer {
            self.reads.insert(user.to_owned(), until.to_owned());
        }
        newer
    }

    fn entry(&mut self, event: &Event, entry: Entry, verified: Option<bool>) -> bool {
        match entry {
            Entry::Message(contents) => self.insert(event, Body::Contents(contents), verified),
            Entry::ReactionAdd { target, emoji } => self.amend(
                &target,
                Amendment::React {
                    sender: event.sender.clone(),
                    emoji,
                    adding: true,
                },
            ),
            Entry::ReactionRemove { target, emoji } => self.amend(
                &target,
                Amendment::React {
                    sender: event.sender.clone(),
                    emoji,
                    adding: false,
                },
            ),
            Entry::Edit { target, text } => self.amend(
                &target,
                Amendment::Edit {
                    sender: event.sender.clone(),
                    text,
                    verified,
                },
            ),
            Entry::Other => false,
        }
    }

    fn amend(&mut self, target: &str, amendment: Amendment) -> bool {
        match self
            .messages
            .iter_mut()
            .find(|message| message.sequence == target)
        {
            Some(message) => {
                message.amend(&amendment);
                true
            }
            None => {
                self.waiting.push((target.to_owned(), amendment));
                false
            }
        }
    }

    fn insert(&mut self, event: &Event, body: Body, verified: Option<bool>) -> bool {
        if event.sequence.is_empty() {
            return false;
        }
        let (key_version, contents_version) = match &event.detail {
            Detail::Message(create) => (create.key_version.clone(), create.contents_version),
            _ => (None, 0),
        };
        let mut message = Message {
            sequence: event.sequence.clone(),
            message_id: event.message_id.clone(),
            sender: event.sender.clone(),
            sent_at_ms: event.created_at_ms,
            body,
            reactions: Vec::new(),
            edited: false,
            verified,
            key_version,
            contents_version,
        };
        let waiting = std::mem::take(&mut self.waiting);
        for (target, amendment) in waiting {
            if target == message.sequence {
                message.amend(&amendment);
            } else {
                self.waiting.push((target, amendment));
            }
        }
        if matches!(message.body, Body::Contents(_) | Body::Unreadable) {
            self.locked
                .retain(|locked| locked.sequence != event.sequence);
        }
        match self
            .messages
            .binary_search_by(|known| compare_sequences(&known.sequence, &message.sequence))
        {
            Ok(index) => {
                let known = &mut self.messages[index];
                if known.body == message.body && known.verified == message.verified {
                    return false;
                }
                if matches!(known.body, Body::Deleted) {
                    return false;
                }
                message.reactions = std::mem::take(&mut known.reactions);
                message.edited = known.edited;
                *known = message;
            }
            Err(index) => {
                self.messages.insert(index, message);
            }
        }
        true
    }
}
