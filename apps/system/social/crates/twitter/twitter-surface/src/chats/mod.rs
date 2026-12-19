mod view;

use std::sync::Arc;
use std::time::Duration;

use rikka_app::prelude::*;
use twitter_chat::{Body, Message};
use twitter_client::{Access, ChatConversation, ChatSnapshot};
use twitter_core::{Error, User};

use crate::app::Twitter;

pub(crate) use view::{finder, others, summary, title, view};

const PULLING: &str = "twitter-chat-pull";
const PULL_PERIOD: Duration = Duration::from_secs(5);
const CHECKING: &str = "twitter-chat-access";
const FINDING: &str = "twitter-chat-people";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Phase {
    Idle,
    Checking,
    Passcode,
    Unlocking,
    Unavailable,
    Loading,
    Ready,
    Failed(String),
}

pub(crate) struct Mail {
    phase: Tracked<Phase>,
    snapshot: Tracked<Arc<ChatSnapshot>>,
}

impl Mail {
    pub(crate) fn new() -> Mail {
        Mail {
            phase: Tracked::new(Phase::Idle),
            snapshot: Tracked::new(Arc::new(ChatSnapshot::default())),
        }
    }

    pub(crate) fn phase(&self) -> &Phase {
        &self.phase
    }

    pub(crate) fn snapshot(&self) -> &Arc<ChatSnapshot> {
        &self.snapshot
    }

    pub(crate) fn unread(&self) -> Option<u64> {
        (*self.phase == Phase::Ready).then(|| {
            self.snapshot
                .conversations
                .iter()
                .filter(|conversation| !conversation.muted && conversation.unread > 0)
                .count() as u64
        })
    }

    fn adopt(&mut self, snapshot: ChatSnapshot) -> bool {
        let changed = snapshot.conversations.len() != self.snapshot.conversations.len()
            || snapshot
                .conversations
                .iter()
                .zip(&self.snapshot.conversations)
                .any(|(new, old)| !Arc::ptr_eq(new, old))
            || snapshot.more != self.snapshot.more;
        if changed {
            *self.snapshot = Arc::new(snapshot);
        }
        changed
    }
}

#[derive(State)]
pub(crate) struct Chats {
    open: Tracked<Option<String>>,
    #[untracked]
    passcode: TextDocument,
    passcode_error: Tracked<Option<String>>,
    #[untracked]
    draft: TextDocument,
    draft_empty: Tracked<bool>,
    reply: Tracked<Option<String>>,
    sending: Tracked<bool>,
    history: Tracked<Option<String>>,
    finder: Tracked<bool>,
    #[untracked]
    query: TextDocument,
    found: Tracked<Vec<Arc<User>>>,
    starting: Tracked<bool>,
    #[untracked]
    inbox_place: Place,
    #[untracked]
    messages_place: Place,
}

impl std::fmt::Debug for Chats {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Chats")
            .field("open", &*self.open)
            .finish_non_exhaustive()
    }
}

impl Chats {
    pub(crate) fn new() -> Chats {
        Chats {
            open: Tracked::new(None),
            passcode: TextDocument::new(""),
            passcode_error: Tracked::new(None),
            draft: TextDocument::new(""),
            draft_empty: Tracked::new(true),
            reply: Tracked::new(None),
            sending: Tracked::new(false),
            history: Tracked::new(None),
            finder: Tracked::new(false),
            query: TextDocument::new(""),
            found: Tracked::new(Vec::new()),
            starting: Tracked::new(false),
            inbox_place: Place::new(),
            messages_place: Place::new(),
        }
    }

    pub(crate) fn reset(&mut self) {
        cancel(FINDING);
        *self = Chats::new();
    }

    pub(crate) fn open_id(&self) -> Option<&str> {
        self.open.as_deref()
    }

    pub(crate) fn passcode(&self) -> &TextDocument {
        &self.passcode
    }

    pub(crate) fn passcode_error(&self) -> Option<&str> {
        self.passcode_error.as_deref()
    }

    pub(crate) fn draft(&self) -> &TextDocument {
        &self.draft
    }

    pub(crate) fn inbox_place(&self) -> &Place {
        &self.inbox_place
    }

    pub(crate) fn messages_place(&self) -> &Place {
        &self.messages_place
    }

    pub(crate) fn can_send(&self) -> bool {
        !*self.draft_empty && !*self.sending
    }

    pub(crate) fn is_sending(&self) -> bool {
        *self.sending
    }

    pub(crate) fn is_loading_history(&self) -> bool {
        self.history.is_some()
    }

    pub(crate) fn is_finding(&self) -> bool {
        *self.finder
    }

    pub(crate) fn query(&self) -> &TextDocument {
        &self.query
    }

    pub(crate) fn found(&self) -> &[Arc<User>] {
        &self.found
    }

    pub(crate) fn is_starting(&self) -> bool {
        *self.starting
    }

    pub(crate) fn typed(&mut self) {
        let empty = self.draft.text().trim().is_empty();
        self.draft_empty.set(empty);
    }

    pub(crate) fn reply_to(&mut self, sequence: String) {
        self.reply.set(Some(sequence));
    }

    pub(crate) fn cancel_reply(&mut self) {
        self.reply.set(None);
    }

    pub(crate) fn close_finder(&mut self) {
        self.finder.set(false);
        self.found.set(Vec::new());
        self.query.set_text("");
    }
}

fn describe(error: &Error) -> String {
    match error {
        Error::WrongPasscode { guesses_remaining } => tr!(
            "twitter.chats.wrong-passcode",
            count = i64::from(*guesses_remaining)
        )
        .to_string(),
        other => other.to_string(),
    }
}

impl Twitter {
    pub(crate) fn mail_phase(&self) -> Phase {
        self.mail().map_or(Phase::Idle, |mail| mail.phase().clone())
    }

    pub(crate) fn mail_snapshot(&self) -> Arc<ChatSnapshot> {
        self.mail().map_or_else(
            || Arc::new(ChatSnapshot::default()),
            |mail| Arc::clone(mail.snapshot()),
        )
    }

    pub(crate) fn opened_chat(&self) -> Option<Arc<ChatConversation>> {
        let open = self.chats().open_id()?;
        self.mail()?
            .snapshot()
            .conversations
            .iter()
            .find(|conversation| conversation.id == open)
            .cloned()
    }

    pub(crate) fn chat_reply(&self) -> Option<Message> {
        let sequence = self.chats().reply.as_deref()?;
        self.opened_chat()?
            .thread
            .messages()
            .iter()
            .find(|message| message.sequence == sequence)
            .cloned()
    }

    pub(crate) fn check_mail(&mut self, key: &str) {
        let Some(client) = self.client_of(key) else {
            return;
        };
        if let Some(linked) = self.linked_mut(key) {
            linked.mail.phase.set(Phase::Checking);
        }
        let chats = client.chats().clone();
        let key = key.to_owned();
        spawn_keyed(
            (CHECKING, key.clone()),
            async move { chats.access().await },
            move |twitter: &mut Twitter, access: twitter_core::Result<Access>| {
                let phase = match access {
                    Ok(Access::Unlocked) => {
                        twitter.load_mail(&key);
                        return;
                    }
                    Ok(Access::Passcode) => Phase::Passcode,
                    Ok(Access::Unavailable) => Phase::Unavailable,
                    Err(error) if error.is_signed_out() => {
                        twitter.signed_out(&key);
                        return;
                    }
                    Err(error) => Phase::Failed(describe(&error)),
                };
                if let Some(linked) = twitter.linked_mut(&key) {
                    linked.mail.phase.set(phase);
                }
            },
        );
    }

    fn load_mail(&mut self, key: &str) {
        let Some(client) = self.client_of(key) else {
            return;
        };
        if let Some(linked) = self.linked_mut(key) {
            linked.mail.phase.set(Phase::Loading);
        }
        let chats = client.chats().clone();
        let key = key.to_owned();
        spawn(
            async move { chats.refresh().await },
            move |twitter: &mut Twitter, loaded: twitter_core::Result<ChatSnapshot>| match loaded {
                Ok(snapshot) => {
                    if let Some(linked) = twitter.linked_mut(&key) {
                        with_animation(Motion::Standard, || {
                            linked.mail.adopt(snapshot);
                            linked.mail.phase.set(Phase::Ready);
                        });
                    }
                    twitter.mail_arrived(&key);
                    let polled = key.clone();
                    every_keyed(
                        (PULLING, key.clone()),
                        PULL_PERIOD,
                        move |twitter: &mut Twitter| {
                            twitter.pull_mail(&polled);
                        },
                    );
                }
                Err(error) if error.is_signed_out() => twitter.signed_out(&key),
                Err(error) => {
                    if let Some(linked) = twitter.linked_mut(&key) {
                        linked.mail.phase.set(Phase::Failed(describe(&error)));
                    }
                }
            },
        );
    }

    pub(crate) fn stop_mail(&mut self, key: &str) {
        unscoped(|| {
            cancel((PULLING, key.to_owned()));
            cancel((CHECKING, key.to_owned()));
        });
    }

    pub(crate) fn land_mail(&mut self, key: &str, outcome: twitter_core::Result<ChatSnapshot>) {
        match outcome {
            Ok(snapshot) => {
                let changed = self.linked_mut(key).is_some_and(|linked| {
                    with_animation(Motion::Standard, || linked.mail.adopt(snapshot))
                });
                match changed {
                    true => self.mail_arrived(key),
                    false => skip_view(),
                }
            }
            Err(error) if error.is_signed_out() => self.signed_out(key),
            Err(error) => {
                skip_view();
                tracing::debug!("failed to update chats: {error}");
            }
        }
    }

    fn mail_arrived(&mut self, key: &str) {
        for id in self.views_of(key) {
            act_keyed(id, Twitter::view_mut, Twitter::read_open_chat);
        }
        self.alert_mail(key);
    }

    fn pull_mail(&mut self, key: &str) {
        skip_view();
        let ready = self
            .linked(key)
            .is_some_and(|linked| *linked.mail.phase == Phase::Ready);
        let Some(client) = self.client_of(key).filter(|_| ready) else {
            return;
        };
        let chats = client.chats().clone();
        let key = key.to_owned();
        spawn(
            async move { chats.pull().await },
            move |twitter: &mut Twitter, outcome: twitter_core::Result<ChatSnapshot>| {
                twitter.land_mail(&key, outcome);
            },
        );
    }

    fn here_landing(
        &self,
    ) -> Option<impl Fn(&mut Twitter, twitter_core::Result<ChatSnapshot>) + Clone + use<>> {
        let key = self.current_key()?.to_owned();
        Some(
            move |twitter: &mut Twitter, outcome: twitter_core::Result<ChatSnapshot>| {
                twitter.land_mail(&key, outcome);
            },
        )
    }

    pub(crate) fn open_chats(&mut self) {
        let Some(key) = self.current_key().map(str::to_owned) else {
            return;
        };
        match self.mail_phase() {
            Phase::Idle | Phase::Failed(_) => {
                act_unscoped(move |twitter: &mut Twitter| twitter.check_mail(&key));
            }
            Phase::Ready => self.read_open_chat(),
            _ => {}
        }
    }

    pub(crate) fn retry_chats(&mut self) {
        if let Some(key) = self.current_key().map(str::to_owned) {
            act_unscoped(move |twitter: &mut Twitter| twitter.check_mail(&key));
        }
    }

    pub(crate) fn unlock_chats(&mut self) {
        let passcode = self.chats().passcode.text();
        if passcode.trim().is_empty() || self.mail_phase() == Phase::Unlocking {
            return;
        }
        let (Some(client), Some(key)) = (self.client(), self.current_key().map(str::to_owned))
        else {
            return;
        };
        if let Some(linked) = self.here_linked_mut() {
            linked.mail.phase.set(Phase::Unlocking);
        }
        self.here_mut().chats.passcode_error.set(None);
        let chats = client.chats().clone();
        spawn(
            async move { chats.unlock(passcode.trim().to_owned()).await },
            move |twitter: &mut Twitter, unlocked: twitter_core::Result<()>| {
                twitter.here_mut().chats.passcode.set_text("");
                match unlocked {
                    Ok(()) => {
                        let key = key.clone();
                        act_unscoped(move |twitter: &mut Twitter| twitter.load_mail(&key));
                    }
                    Err(error) => {
                        if let Some(linked) = twitter.linked_mut(&key) {
                            linked.mail.phase.set(Phase::Passcode);
                        }
                        twitter
                            .here_mut()
                            .chats
                            .passcode_error
                            .set(Some(describe(&error)));
                    }
                }
            },
        );
    }

    pub(crate) fn more_chats(&mut self) {
        skip_view();
        if !self.mail_snapshot().more {
            return;
        }
        let (Some(client), Some(landing)) = (self.client(), self.here_landing()) else {
            return;
        };
        let chats = client.chats().clone();
        spawn_keyed(
            "twitter-chat-inbox",
            async move { chats.more_inbox().await },
            landing,
        );
    }

    pub(crate) fn open_chat(&mut self, conversation: String) {
        if self.chats().open_id() == Some(conversation.as_str()) {
            return;
        }
        let chats = &mut self.here_mut().chats;
        with_animation(Motion::Standard, || {
            chats.open.set(Some(conversation));
            chats.reply.set(None);
        });
        chats.draft.set_text("");
        chats.draft_empty.set(true);
        self.read_open_chat();
        let thin = self.opened_chat().is_some_and(|conversation| {
            conversation.thread.messages().len() < 2 && conversation.has_more
        });
        if thin {
            self.older_chat();
        }
    }

    pub(crate) fn close_chat(&mut self) {
        let chats = &mut self.here_mut().chats;
        with_animation(Motion::Standard, || chats.open.set(None));
    }

    pub(crate) fn read_open_chat(&mut self) {
        let Some(conversation) = self.opened_chat() else {
            skip_view();
            return;
        };
        let shown = self.is_thread() || self.nav().top() == &crate::navigation::Route::Messages;
        if conversation.unread == 0 || !shown {
            skip_view();
            return;
        }
        let (Some(client), Some(landing)) = (self.client(), self.here_landing()) else {
            return;
        };
        let id = conversation.id.clone();
        let chats = client.chats().clone();
        spawn(async move { chats.mark_read(id).await }, landing);
    }

    pub(crate) fn older_chat(&mut self) {
        let Some(conversation) = self.opened_chat() else {
            skip_view();
            return;
        };
        if !conversation.has_more || self.chats().history.is_some() {
            skip_view();
            return;
        }
        let (Some(client), Some(landing)) = (self.client(), self.here_landing()) else {
            return;
        };
        let id = conversation.id.clone();
        self.here_mut().chats.history.set(Some(id.clone()));
        let chats = client.chats().clone();
        spawn(
            async move { chats.history(id).await },
            move |twitter: &mut Twitter, loaded: twitter_core::Result<ChatSnapshot>| {
                twitter.here_mut().chats.history.set(None);
                landing(twitter, loaded);
            },
        );
    }

    pub(crate) fn send_chat(&mut self) {
        let text = self.chats().draft.text();
        let text = text.trim().to_owned();
        let Some(conversation) = self.chats().open_id().map(str::to_owned) else {
            return;
        };
        if text.is_empty() || self.chats().is_sending() {
            return;
        }
        let (Some(client), Some(landing)) = (self.client(), self.here_landing()) else {
            return;
        };
        let reply = (*self.chats().reply).clone();
        self.here_mut().chats.sending.set(true);
        let chats = client.chats().clone();
        spawn(
            async move { chats.send(conversation, text, reply).await },
            move |twitter: &mut Twitter, sent: twitter_core::Result<ChatSnapshot>| {
                twitter.here_mut().chats.sending.set(false);
                match sent {
                    Ok(snapshot) => {
                        let chats = &mut twitter.here_mut().chats;
                        chats.draft.set_text("");
                        chats.draft_empty.set(true);
                        chats.reply.set(None);
                        landing(twitter, Ok(snapshot));
                    }
                    Err(error) if error.is_signed_out() => landing(twitter, Err(error)),
                    Err(error) => twitter.show_toast(describe(&error)),
                }
            },
        );
    }

    pub(crate) fn react_chat(&mut self, sequence: String, emoji: String) {
        let Some(conversation) = self.opened_chat() else {
            return;
        };
        let me = self.me().map(|me| me.id.to_string()).unwrap_or_default();
        let adding = !conversation
            .thread
            .messages()
            .iter()
            .find(|message| message.sequence == sequence)
            .is_some_and(|message| {
                message
                    .reactions
                    .iter()
                    .any(|reaction| reaction.emoji == emoji && reaction.senders.contains(&me))
            });
        let (Some(client), Some(landing)) = (self.client(), self.here_landing()) else {
            return;
        };
        let id = conversation.id.clone();
        let chats = client.chats().clone();
        spawn(
            async move { chats.react(id, sequence, emoji, adding).await },
            move |twitter: &mut Twitter, reacted: twitter_core::Result<ChatSnapshot>| match reacted
            {
                Err(error) if !error.is_signed_out() => twitter.show_toast(describe(&error)),
                other => landing(twitter, other),
            },
        );
    }

    pub(crate) fn copy_chat_text(&mut self, sequence: String) {
        let text = self.opened_chat().and_then(|conversation| {
            conversation
                .thread
                .messages()
                .iter()
                .find(|message| message.sequence == sequence)
                .and_then(|message| match &message.body {
                    Body::Contents(contents) => Some(contents.text.clone()),
                    _ => None,
                })
        });
        if let Some(text) = text {
            rikka_ui::clipboard::set_text(&text);
            self.show_toast(tr!("twitter.toast.copied").to_string());
        }
    }

    pub(crate) fn open_finder(&mut self) {
        self.here_mut().chats.finder.set(true);
    }

    pub(crate) fn find_people(&mut self) {
        let query = self.chats().query.text();
        let query = query.trim().to_owned();
        if query.is_empty() {
            cancel(FINDING);
            self.here_mut().chats.found.set(Vec::new());
            return;
        }
        let Some(client) = self.client() else {
            return;
        };
        let chats = client.chats().clone();
        spawn_keyed(
            FINDING,
            async move { chats.people(query).await },
            |twitter: &mut Twitter, found: twitter_core::Result<Vec<Arc<User>>>| match found {
                Ok(found) => twitter.here_mut().chats.found.set(found),
                Err(error) => {
                    skip_view();
                    tracing::debug!("failed to search chat people: {error}");
                }
            },
        );
    }

    pub(crate) fn start_chat(&mut self, user: Arc<User>) {
        if self.chats().is_starting() {
            return;
        }
        let (Some(client), Some(landing)) = (self.client(), self.here_landing()) else {
            return;
        };
        self.here_mut().chats.starting.set(true);
        let chats = client.chats().clone();
        spawn(
            async move { chats.start(user).await },
            move |twitter: &mut Twitter, started: twitter_core::Result<(String, ChatSnapshot)>| {
                twitter.here_mut().chats.starting.set(false);
                match started {
                    Ok((conversation, snapshot)) => {
                        twitter.here_mut().chats.close_finder();
                        landing(twitter, Ok(snapshot));
                        twitter.open_chat(conversation);
                    }
                    Err(error) if error.is_signed_out() => landing(twitter, Err(error)),
                    Err(error) => twitter.show_toast(describe(&error)),
                }
            },
        );
    }

    pub(crate) fn message_user(&mut self, user: Arc<User>) {
        self.go(crate::navigation::Destination::Messages);
        if self.mail_phase() == Phase::Ready {
            self.start_chat(user);
        } else {
            self.show_toast(tr!("twitter.chats.unlock-first").to_string());
        }
    }
}
