use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use rikka_account_book::FolderSecret;
use rikka_sync::Mutex;
use serde_json::{Value, json};
use twitter_chat::{
    Attachment, Body, Detail, Event, Identity, Keys, Message, Recipient, ReplyPreview, Thread,
    canonical_conversation, compare_sequences, decode_base64, decode_event_base64,
};
use twitter_core::{Error, Result, User, UserId};
use twitter_web::xchat::responses::{self, Group, InboxConversation, PublicKeys};
use twitter_web::xchat::{
    self, ActionSignature, InboxCursor, KeyChange, MessageCreate, ParticipantKey,
};

use crate::runtime::run;
use crate::session::Session;

const MEDIA_BASE: &str = "https://ton.x.com/i/ton/data/xchat_media";
const SECRET_LABEL: &str = "XChat keys";
const REALM_TIMEOUT: Duration = Duration::from_secs(30);
const PULL_LIMIT: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Unlocked,
    Passcode,
    Unavailable,
}

#[derive(Clone, Debug)]
pub struct ChatConversation {
    pub id: String,
    pub group: Option<Group>,
    pub muted: bool,
    pub members: Vec<UserId>,
    pub thread: Arc<Thread>,
    pub has_more: bool,
    pub unread: usize,
}

#[derive(Clone, Debug, Default)]
pub struct ChatSnapshot {
    pub conversations: Vec<Arc<ChatConversation>>,
    pub users: HashMap<UserId, Arc<User>>,
    pub more: bool,
}

struct Room {
    group: Option<Group>,
    muted: bool,
    members: Vec<UserId>,
    thread: Thread,
    has_more: bool,
    shared: Option<Arc<ChatConversation>>,
}

#[derive(Default)]
struct State {
    keys: Option<Keys>,
    own: Option<PublicKeys>,
    signers: HashMap<String, Option<Vec<u8>>>,
    rooms: HashMap<String, Room>,
    users: HashMap<UserId, Arc<User>>,
    inbox: Option<InboxCursor>,
    cursor: Option<String>,
}

struct Inner {
    session: Arc<Session>,
    me: UserId,
    secret: Option<FolderSecret>,
    state: Mutex<State>,
}

#[derive(Clone)]
pub struct Chats {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for Chats {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Chats")
            .field("me", &self.inner.me)
            .finish_non_exhaustive()
    }
}

fn unreadable(error: twitter_chat::Error) -> Error {
    Error::unreadable(error)
}

fn vault_error(error: twitter_juicebox::Error) -> Error {
    match error {
        twitter_juicebox::Error::WrongPin { guesses_remaining } => {
            Error::WrongPasscode { guesses_remaining }
        }
        twitter_juicebox::Error::NotRegistered => {
            Error::Missing("the chat keys of this account".to_owned())
        }
        twitter_juicebox::Error::InvalidAuth => Error::Denied(error.to_string()),
        twitter_juicebox::Error::RateLimited => Error::Throttled(Duration::from_secs(60)),
        twitter_juicebox::Error::Unreachable(detail) => Error::Unreachable(detail),
        other => Error::unreadable(other),
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as i64)
}

fn decode_all(encoded: &[String]) -> Vec<Event> {
    encoded
        .iter()
        .filter_map(|text| match decode_event_base64(text) {
            Ok(event) => Some(event),
            Err(error) => {
                tracing::debug!("skipped an undecodable chat event: {error}");
                None
            }
        })
        .collect()
}

fn direct_members(conversation: &str) -> Vec<UserId> {
    canonical_conversation(conversation)
        .split(':')
        .filter_map(|part| part.parse().ok())
        .collect()
}

struct RealmHttp(rikka_net::Client);

impl twitter_juicebox::Http for RealmHttp {
    async fn post(
        &self,
        url: String,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
    ) -> std::result::Result<twitter_juicebox::Response, String> {
        let mut request = self.0.post(url.as_str()).body(body);
        for (name, value) in headers {
            request = request.header(name, value);
        }
        let response = request.send().await.map_err(|error| error.to_string())?;
        let status = response.status().as_u16();
        let body = response.bytes().await.map_err(|error| error.to_string())?;
        Ok(twitter_juicebox::Response {
            status,
            body: body.to_vec(),
        })
    }
}

impl State {
    fn room(&mut self, conversation: &str) -> &mut Room {
        self.rooms
            .entry(canonical_conversation(conversation))
            .or_insert_with(|| Room {
                group: None,
                muted: false,
                members: direct_members(conversation),
                thread: Thread::new(),
                has_more: true,
                shared: None,
            })
    }

    fn unknown_senders(&self, events: &[Event]) -> Vec<UserId> {
        let senders: HashSet<UserId> = events
            .iter()
            .filter(|event| matches!(event.detail, Detail::Message(_)))
            .filter(|event| !self.signers.contains_key(&event.sender))
            .filter_map(|event| event.sender.parse().ok())
            .collect();
        senders.into_iter().collect()
    }

    fn learn_signers(&mut self, keys: Vec<PublicKeys>, asked: &[UserId]) {
        for asked in asked {
            self.signers.entry(asked.to_string()).or_insert(None);
        }
        for record in keys {
            let key = record
                .signing_key
                .as_deref()
                .and_then(|key| decode_base64(key).ok());
            self.signers.insert(record.user.to_string(), key);
        }
    }

    fn advance(&mut self, sequence: &str) {
        if sequence.is_empty() {
            return;
        }
        let newer = self
            .cursor
            .as_deref()
            .is_none_or(|known| compare_sequences(sequence, known).is_gt());
        if newer {
            self.cursor = Some(sequence.to_owned());
        }
    }

    fn absorb(&mut self, events: &[Event]) {
        for event in events {
            self.advance(&event.sequence);
        }
        let Some(keys) = self.keys.as_mut() else {
            return;
        };
        let mut rekeyed = HashSet::new();
        for event in events {
            if keys.absorb(event) {
                rekeyed.insert(canonical_conversation(&event.conversation));
            }
        }
        for event in events {
            if matches!(event.detail, Detail::KeyChange(_)) || event.conversation.is_empty() {
                continue;
            }
            let signer = self.signers.get(&event.sender).cloned().flatten();
            let keys = self.keys.as_ref().expect("keys are present");
            let room = self
                .rooms
                .entry(canonical_conversation(&event.conversation))
                .or_insert_with(|| Room {
                    group: None,
                    muted: false,
                    members: direct_members(&event.conversation),
                    thread: Thread::new(),
                    has_more: true,
                    shared: None,
                });
            if matches!(event.detail, Detail::ConversationDelete) {
                room.thread = Thread::new();
                room.shared = None;
                continue;
            }
            if room.thread.absorb(keys, event, signer.as_deref()) {
                room.shared = None;
            }
        }
        let keys = self.keys.as_ref().expect("keys are present");
        let signers = &self.signers;
        for conversation in rekeyed {
            if let Some(room) = self.rooms.get_mut(&conversation)
                && room
                    .thread
                    .reopen(keys, |sender| signers.get(sender).cloned().flatten())
            {
                room.shared = None;
            }
        }
    }

    fn adopt(&mut self, conversation: InboxConversation) -> Vec<Event> {
        for user in &conversation.users {
            self.users.insert(user.id, user.clone());
        }
        let room = self.room(&conversation.id);
        room.group = conversation.group;
        room.muted = conversation.muted;
        if !conversation.members.is_empty() {
            room.members = conversation.members;
        }
        room.has_more = conversation.has_more;
        room.shared = None;
        let mut events = decode_all(&conversation.key_events);
        events.extend(decode_all(&conversation.latest_events));
        events.extend(decode_all(&conversation.read_events));
        events
    }

    fn snapshot(&mut self, me: UserId) -> ChatSnapshot {
        let me = me.to_string();
        let mut conversations: Vec<Arc<ChatConversation>> = self
            .rooms
            .iter_mut()
            .map(|(id, room)| {
                room.shared
                    .get_or_insert_with(|| {
                        Arc::new(ChatConversation {
                            id: id.clone(),
                            group: room.group.clone(),
                            muted: room.muted,
                            members: room.members.clone(),
                            unread: room.thread.unread_for(&me),
                            thread: Arc::new(room.thread.clone()),
                            has_more: room.has_more,
                        })
                    })
                    .clone()
            })
            .collect();
        conversations.sort_by(|left, right| {
            let newest = |conversation: &ChatConversation| {
                conversation
                    .thread
                    .newest_sequence()
                    .unwrap_or_default()
                    .to_owned()
            };
            compare_sequences(&newest(right), &newest(left))
        });
        ChatSnapshot {
            conversations,
            users: self.users.clone(),
            more: self.inbox.is_some(),
        }
    }
}

impl Chats {
    pub(crate) fn new(session: Arc<Session>, me: UserId, secret: Option<FolderSecret>) -> Chats {
        Chats {
            inner: Arc::new(Inner {
                session,
                me,
                secret,
                state: Mutex::new(State::default()),
            }),
        }
    }

    #[must_use]
    pub fn me(&self) -> UserId {
        self.inner.me
    }

    async fn task<T, F>(&self, work: impl FnOnce(Arc<Inner>) -> F) -> Result<T>
    where
        F: Future<Output = Result<T>> + Send + 'static,
        T: Send + 'static,
    {
        run(work(self.inner.clone())).await
    }

    pub async fn access(&self) -> Result<Access> {
        self.task(|inner| async move { inner.access().await }).await
    }

    pub async fn unlock(&self, passcode: String) -> Result<()> {
        self.task(|inner| async move { inner.unlock(passcode).await })
            .await
    }

    pub async fn forget(&self) -> Result<()> {
        self.task(|inner| async move {
            *inner.state.lock() = State::default();
            if let Some(secret) = &inner.secret {
                secret
                    .renew(SECRET_LABEL, &Value::Null)
                    .await
                    .map_err(|error| Error::Storage(error.to_string()))?;
            }
            Ok(())
        })
        .await
    }

    pub async fn refresh(&self) -> Result<ChatSnapshot> {
        self.task(|inner| async move { inner.refresh().await })
            .await
    }

    pub async fn more_inbox(&self) -> Result<ChatSnapshot> {
        self.task(|inner| async move { inner.more_inbox().await })
            .await
    }

    pub async fn pull(&self) -> Result<ChatSnapshot> {
        self.task(|inner| async move { inner.pull().await }).await
    }

    pub async fn history(&self, conversation: String) -> Result<ChatSnapshot> {
        self.task(|inner| async move { inner.history(&conversation).await })
            .await
    }

    pub async fn send(
        &self,
        conversation: String,
        text: String,
        reply: Option<String>,
    ) -> Result<ChatSnapshot> {
        self.task(|inner| async move { inner.send(&conversation, &text, reply.as_deref()).await })
            .await
    }

    pub async fn react(
        &self,
        conversation: String,
        sequence: String,
        emoji: String,
        adding: bool,
    ) -> Result<ChatSnapshot> {
        self.task(|inner| async move {
            let outgoing = {
                let state = inner.state.lock();
                let keys = state.keys.as_ref().ok_or(Error::Locked)?;
                keys.compose_reaction(&conversation, &sequence, &emoji, adding)
                    .map_err(unreadable)?
            };
            inner.deliver(outgoing).await
        })
        .await
    }

    pub async fn mark_read(&self, conversation: String) -> Result<ChatSnapshot> {
        self.task(|inner| async move { inner.mark_read(&conversation).await })
            .await
    }

    pub async fn start(&self, user: Arc<User>) -> Result<(String, ChatSnapshot)> {
        self.task(|inner| async move { inner.start(user).await })
            .await
    }

    pub async fn people(&self, query: String) -> Result<Vec<Arc<User>>> {
        self.task(|inner| async move {
            let response = inner
                .session
                .graphql(&xchat::chat_typeahead(&query))
                .await?;
            let me = inner.me;
            Ok(responses::chat_typeahead(&response)
                .into_iter()
                .filter(|user| user.id != me)
                .collect())
        })
        .await
    }

    pub async fn media(
        &self,
        conversation: String,
        sequence: String,
        attachment: usize,
    ) -> Result<Vec<u8>> {
        self.task(|inner| async move { inner.media(&conversation, &sequence, attachment).await })
            .await
    }
}

impl Inner {
    async fn own_keys(&self, with_vault: bool) -> Result<Option<PublicKeys>> {
        let response = self
            .session
            .graphql(&xchat::public_keys(&[self.me], with_vault))
            .await?;
        Ok(responses::public_keys(&response)
            .into_iter()
            .find(|keys| keys.user == self.me))
    }

    fn install(&self, own: PublicKeys, blob: &[u8]) -> Result<()> {
        let identity = Identity::from_blob(self.me.to_string(), own.version.clone(), blob)
            .map_err(unreadable)?;
        let mut state = self.state.lock();
        state
            .signers
            .insert(self.me.to_string(), Some(identity.signing_public_key()));
        state.keys = Some(Keys::new(identity));
        state.own = Some(own);
        Ok(())
    }

    async fn access(&self) -> Result<Access> {
        if self.state.lock().keys.is_some() {
            return Ok(Access::Unlocked);
        }
        let Some(own) = self.own_keys(false).await? else {
            return Ok(Access::Unavailable);
        };
        if let Some(secret) = &self.secret {
            let kept: Option<Value> = secret.kept().await.map_err(|_| Error::Locked)?;
            let saved = kept.as_ref().and_then(|kept| {
                let version = kept.get("version")?.as_str()?;
                let blob = STANDARD.decode(kept.get("blob")?.as_str()?).ok()?;
                (version == own.version).then_some(blob)
            });
            if let Some(blob) = saved {
                self.install(own, &blob)?;
                return Ok(Access::Unlocked);
            }
        }
        Ok(Access::Passcode)
    }

    async fn unlock(&self, passcode: String) -> Result<()> {
        let own = self
            .own_keys(true)
            .await?
            .ok_or_else(|| Error::Missing("the chat keys of this account".to_owned()))?;
        let vault = own
            .vault
            .clone()
            .ok_or_else(|| Error::unreadable("no key vault for the chat keys"))?;
        let tokens: HashMap<String, String> = vault.tokens.into_iter().collect();
        let configuration = twitter_juicebox::Configuration::from_x(&vault.configuration, &tokens)
            .map_err(vault_error)?;
        let http = rikka_net::Client::builder()
            .timeout(REALM_TIMEOUT)
            .build()
            .map(RealmHttp)
            .map_err(Error::unreachable)?;
        let blob = twitter_juicebox::recover(&http, &configuration, passcode.as_bytes())
            .await
            .map_err(vault_error)?;
        self.install(own.clone(), &blob)?;
        if let Some(secret) = &self.secret {
            let kept = json!({ "version": own.version, "blob": STANDARD.encode(&blob[..]) });
            if let Err(error) = secret.keep(SECRET_LABEL, &kept).await {
                tracing::warn!("failed to keep the chat keys: {error}");
            }
        }
        Ok(())
    }

    async fn fetch_signers(&self, events: &[Event]) -> Result<()> {
        let unknown = self.state.lock().unknown_senders(events);
        if unknown.is_empty() {
            return Ok(());
        }
        let response = self
            .session
            .graphql(&xchat::public_keys(&unknown, false))
            .await?;
        let keys = responses::public_keys(&response);
        self.state.lock().learn_signers(keys, &unknown);
        Ok(())
    }

    async fn fold(&self, events: Vec<Event>) -> Result<ChatSnapshot> {
        if let Err(error) = self.fetch_signers(&events).await {
            tracing::debug!("failed to fetch chat signing keys: {error}");
        }
        let mut state = self.state.lock();
        state.absorb(&events);
        Ok(state.snapshot(self.me))
    }

    fn locked(&self) -> Result<()> {
        if self.state.lock().keys.is_some() {
            Ok(())
        } else {
            Err(Error::Locked)
        }
    }

    async fn refresh(&self) -> Result<ChatSnapshot> {
        self.locked()?;
        let response = self.session.graphql(&xchat::initial_page()).await?;
        let page = responses::initial_page(&response)?;
        let events = {
            let mut state = self.state.lock();
            state.inbox = page.next;
            for sequence in [&page.events.next, &page.newest_sequence_id]
                .into_iter()
                .flatten()
            {
                state.advance(sequence);
            }
            let mut events = Vec::new();
            for conversation in page.conversations {
                events.extend(state.adopt(conversation));
            }
            events.extend(decode_all(&page.events.events));
            events
        };
        self.fold(events).await
    }

    async fn more_inbox(&self) -> Result<ChatSnapshot> {
        self.locked()?;
        let Some(cursor) = self.state.lock().inbox.clone() else {
            return Ok(self.state.lock().snapshot(self.me));
        };
        let response = self.session.graphql(&xchat::inbox_page(&cursor)).await?;
        let page = responses::inbox_page(&response)?;
        let events = {
            let mut state = self.state.lock();
            state.inbox = page.next;
            let mut events = Vec::new();
            for conversation in page.conversations {
                events.extend(state.adopt(conversation));
            }
            events
        };
        self.fold(events).await
    }

    async fn pull(&self) -> Result<ChatSnapshot> {
        self.locked()?;
        let mut events = Vec::new();
        for _ in 0..PULL_LIMIT {
            let Some(cursor) = self.state.lock().cursor.clone() else {
                break;
            };
            let response = self.session.graphql(&xchat::events_page(&cursor)).await?;
            let page = responses::events(&response)?;
            let finished = page.next.is_none() || page.events.is_empty();
            events.extend(decode_all(&page.events));
            if let Some(next) = &page.next {
                self.state.lock().advance(next);
            }
            if finished {
                break;
            }
        }
        self.fold(events).await
    }

    async fn history(&self, conversation: &str) -> Result<ChatSnapshot> {
        self.locked()?;
        let canonical = canonical_conversation(conversation);
        let (before, min_key) = {
            let mut state = self.state.lock();
            let before = state
                .room(&canonical)
                .thread
                .oldest_sequence()
                .unwrap_or("0")
                .to_owned();
            let min_key = state
                .keys
                .as_ref()
                .and_then(|keys| keys.latest_version(&canonical))
                .unwrap_or_else(|| "0".to_owned());
            (before, min_key)
        };
        let response = self
            .session
            .graphql(&xchat::conversation_page(&canonical, &before, &min_key))
            .await?;
        let page = responses::conversation_page(&response)?;
        let mut events = decode_all(&page.key_events);
        events.extend(decode_all(&page.events));
        {
            let mut state = self.state.lock();
            let room = state.room(&canonical);
            room.has_more = page.has_more && !page.events.is_empty();
            room.shared = None;
        }
        self.fold(events).await
    }

    async fn deliver(&self, outgoing: twitter_chat::Outgoing) -> Result<ChatSnapshot> {
        let request = xchat::send_message(&MessageCreate {
            conversation: outgoing.conversation.clone(),
            message_id: outgoing.message_id.clone(),
            encoded_event: outgoing.encoded_create_event.clone(),
            encoded_signature: outgoing.encoded_signature.clone(),
        });
        let response = self.session.graphql(&request).await?;
        let stored = responses::sent_message(&response)?;
        let events = match stored.as_deref().map(decode_event_base64) {
            Some(Ok(event)) => vec![event],
            _ => Vec::new(),
        };
        if events.is_empty() {
            return self.pull().await;
        }
        self.fold(events).await
    }

    async fn send(
        &self,
        conversation: &str,
        text: &str,
        reply: Option<&str>,
    ) -> Result<ChatSnapshot> {
        let outgoing = {
            let state = self.state.lock();
            let keys = state.keys.as_ref().ok_or(Error::Locked)?;
            let preview = reply.and_then(|sequence| {
                let room = state.rooms.get(&canonical_conversation(conversation))?;
                let message = room
                    .thread
                    .messages()
                    .iter()
                    .find(|message| message.sequence == sequence)?;
                let sender_name = message
                    .sender
                    .parse::<UserId>()
                    .ok()
                    .and_then(|id| state.users.get(&id))
                    .map(|user| user.name.clone());
                Some(ReplyPreview {
                    sender: message.sender.parse().ok(),
                    text: match &message.body {
                        Body::Contents(contents) => Some(contents.text.clone()),
                        _ => None,
                    },
                    sequence: Some(message.sequence.clone()),
                    message_id: Some(message.message_id.clone()),
                    sender_name,
                })
            });
            keys.compose_text(conversation, text, preview.as_ref())
                .map_err(unreadable)?
        };
        self.deliver(outgoing).await
    }

    async fn mark_read(&self, conversation: &str) -> Result<ChatSnapshot> {
        let me = self.me.to_string();
        let encoded = {
            let mut state = self.state.lock();
            let canonical = canonical_conversation(conversation);
            let Some(newest) = state
                .rooms
                .get(&canonical)
                .and_then(|room| room.thread.newest_sequence())
                .map(str::to_owned)
            else {
                return Ok(state.snapshot(self.me));
            };
            let room = state.room(&canonical);
            if !room.thread.read(&me, &newest) {
                return Ok(state.snapshot(self.me));
            }
            room.shared = None;
            let keys = state.keys.as_ref().ok_or(Error::Locked)?;
            keys.mark_read(&canonical, &newest, now_ms())
                .map_err(unreadable)?
        };
        let response = self.session.graphql(&xchat::send_event(&encoded)).await?;
        responses::sent_event(&response)?;
        Ok(self.state.lock().snapshot(self.me))
    }

    async fn start(&self, user: Arc<User>) -> Result<(String, ChatSnapshot)> {
        self.locked()?;
        let conversation = canonical_conversation(&format!("{}:{}", self.me, user.id));
        let ready = {
            let mut state = self.state.lock();
            state.users.insert(user.id, user.clone());
            let has_keys = state
                .keys
                .as_ref()
                .is_some_and(|keys| keys.has_keys(&conversation));
            has_keys.then(|| state.snapshot(self.me))
        };
        if let Some(snapshot) = ready {
            return Ok((conversation, snapshot));
        }
        let response = self
            .session
            .graphql(&xchat::public_keys(&[self.me, user.id], false))
            .await?;
        let records = responses::public_keys(&response);
        let recipients = records
            .iter()
            .map(|record| {
                Ok(Recipient {
                    user: record.user.to_string(),
                    key_version: record.version.clone(),
                    identity_key: decode_base64(&record.identity_key).map_err(unreadable)?,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        if !recipients
            .iter()
            .any(|recipient| recipient.user == user.id.to_string())
        {
            return Err(Error::Denied(format!(
                "@{} can't receive chats",
                user.handle
            )));
        }
        let change = {
            let mut state = self.state.lock();
            state.learn_signers(records, &[user.id]);
            let keys = state.keys.as_mut().ok_or(Error::Locked)?;
            keys.start(&conversation, &recipients, &now_ms().to_string())
                .map_err(unreadable)?
        };
        let request = xchat::add_conversation_keys(&KeyChange {
            conversation: change.conversation.clone(),
            version: change.version.clone(),
            participants: change
                .participants
                .iter()
                .filter_map(|participant| {
                    Some(ParticipantKey {
                        user: participant.user.parse().ok()?,
                        wrapped_key: participant.wrapped_key.clone(),
                        public_key_version: participant.public_key_version.clone(),
                    })
                })
                .collect(),
            signature: ActionSignature {
                message_id: change.signature.message_id.clone(),
                encoded_detail: change.signature.encoded_detail.clone(),
                signature: change.signature.signature.clone(),
                signature_version: change.signature.signature_version.clone(),
                public_key_version: change.signature.public_key_version.clone(),
                signing_public_key: change.signature.signing_public_key.clone(),
            },
        });
        let response = self.session.graphql(&request).await?;
        responses::added_keys(&response)?;
        let mut state = self.state.lock();
        let room = state.room(&conversation);
        room.has_more = false;
        room.shared = None;
        Ok((conversation, state.snapshot(self.me)))
    }

    async fn media(
        &self,
        conversation: &str,
        sequence: &str,
        attachment: usize,
    ) -> Result<Vec<u8>> {
        let canonical = canonical_conversation(conversation);
        let (message, hash) = {
            let state = self.state.lock();
            let message: Message = state
                .rooms
                .get(&canonical)
                .and_then(|room| {
                    room.thread
                        .messages()
                        .iter()
                        .find(|message| message.sequence == sequence)
                        .cloned()
                })
                .ok_or_else(|| Error::Missing("the chat message".to_owned()))?;
            let hash = match &message.body {
                Body::Contents(contents) => match contents.attachments.get(attachment) {
                    Some(Attachment::Media(media)) => media.hash_key.clone(),
                    _ => return Err(Error::Missing("the attachment".to_owned())),
                },
                _ => return Err(Error::Missing("the attachment".to_owned())),
            };
            (message, hash)
        };
        let url = format!(
            "{MEDIA_BASE}/{canonical}/{}",
            twitter_web::encode_component(&hash)
        );
        let encrypted = self.session.bytes(&url).await?;
        let state = self.state.lock();
        let keys = state.keys.as_ref().ok_or(Error::Locked)?;
        keys.open_file(&canonical, &message, attachment, &encrypted)
            .map_err(unreadable)
    }
}
