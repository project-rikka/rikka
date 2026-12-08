use std::collections::HashMap;
use std::num::NonZeroU32;
use std::sync::Arc;

use futures_channel::oneshot;
use futures_util::StreamExt;
use rikka_secrets_protocol::names::{BUS_NAME, SERVICE_INTERFACE, SERVICE_PATH, SESSION_INTERFACE};
use rikka_sync::Mutex;
use zbus::fdo::{DBusProxy, NameOwnerChanged, RequestNameFlags, RequestNameReply};
use zbus::message::{Flags, Type};
use zbus::names::{BusName, OwnedUniqueName, WellKnownName};
use zbus::zvariant::{OwnedObjectPath, OwnedValue};
use zbus::{Connection, MatchRule, Message, MessageStream, Task};

use crate::error::{Error, Result};
use crate::{body, policy};

const DENIED: &str = "org.freedesktop.DBus.Error.AccessDenied";
const FAILED: &str = "org.freedesktop.DBus.Error.Failed";
const DAEMON: &str = "org.freedesktop.DBus";
const NAME_OWNER_CHANGED: &str = "NameOwnerChanged";
const OPEN_SESSION: &str = "OpenSession";
const CLOSE: &str = "Close";

#[derive(Debug)]
pub struct SecretsRelay {
    relay: Arc<Relay>,
    ended: oneshot::Receiver<()>,
    _calls: Task<()>,
    _answers: Task<()>,
}

type Pending = HashMap<NonZeroU32, oneshot::Sender<Message>>;

struct Relay {
    keyring: Connection,
    relayed: Connection,
    pending: Mutex<Option<Pending>>,
    owner: Mutex<Option<OwnedUniqueName>>,
    sessions: Mutex<HashMap<OwnedUniqueName, Vec<OwnedObjectPath>>>,
    ended: Mutex<Option<oneshot::Sender<()>>>,
}

impl SecretsRelay {
    pub async fn start(keyring: Connection, relayed: Connection) -> Result<SecretsRelay> {
        let answers = MessageStream::from(&keyring);
        let calls = MessageStream::from(&relayed);

        let keyring_bus = DBusProxy::new(&keyring).await?;
        keyring_bus.add_match_rule(keyring_signals()?).await?;
        keyring_bus.add_match_rule(owner_changes()?).await?;
        let owner = keyring_bus
            .get_name_owner(BusName::from_static_str(BUS_NAME).map_err(zbus::Error::from)?)
            .await
            .ok();

        let relayed_bus = DBusProxy::new(&relayed).await?;
        relayed_bus.add_match_rule(departures()?).await?;
        let claimed = relayed_bus
            .request_name(
                WellKnownName::from_static_str(BUS_NAME).map_err(zbus::Error::from)?,
                RequestNameFlags::DoNotQueue.into(),
            )
            .await?;
        if claimed != RequestNameReply::PrimaryOwner {
            return Err(Error::Taken);
        }

        let (end, ended) = oneshot::channel();
        let relay = Arc::new(Relay {
            keyring,
            relayed,
            pending: Mutex::new(Some(Pending::new())),
            owner: Mutex::new(owner),
            sessions: Mutex::default(),
            ended: Mutex::new(Some(end)),
        });
        let executor = relay.relayed.executor();
        Ok(SecretsRelay {
            relay: Arc::clone(&relay),
            ended,
            _calls: executor.spawn(
                Arc::clone(&relay).serve_calls(calls),
                "rikka-secrets-relay-calls",
            ),
            _answers: executor.spawn(
                Arc::clone(&relay).serve_answers(answers),
                "rikka-secrets-relay-answers",
            ),
        })
    }

    pub async fn closed(&mut self) {
        if (&mut self.ended).await.is_err() {
            tracing::debug!("the relay ended without saying so");
        }
    }
}

impl Drop for SecretsRelay {
    fn drop(&mut self) {
        self.relay.close();
    }
}

impl std::fmt::Debug for Relay {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Relay").finish_non_exhaustive()
    }
}

impl Relay {
    fn close(&self) {
        *self.pending.lock() = None;
    }

    fn end(&self) {
        if let Some(end) = self.ended.lock().take()
            && end.send(()).is_err()
        {
            tracing::trace!("nobody waits for the relay to end");
        }
    }

    async fn serve_calls(self: Arc<Self>, mut calls: MessageStream) {
        while let Some(message) = calls.next().await {
            let message = match message {
                Ok(message) => message,
                Err(error) => {
                    tracing::debug!(%error, "unreadable message on the relayed bus");
                    continue;
                }
            };
            match message.header().message_type() {
                Type::MethodCall => {
                    let relay = Arc::clone(&self);
                    self.relayed
                        .executor()
                        .spawn(
                            async move { relay.answer(message).await },
                            "rikka-secrets-relay-call",
                        )
                        .detach();
                }
                Type::Signal => self.departed(&message),
                Type::MethodReturn | Type::Error => {}
            }
        }
        self.end();
    }

    async fn serve_answers(self: Arc<Self>, mut answers: MessageStream) {
        while let Some(message) = answers.next().await {
            let message = match message {
                Ok(message) => message,
                Err(error) => {
                    tracing::debug!(%error, "unreadable message from the keyring's bus");
                    continue;
                }
            };
            let header = message.header();
            match header.message_type() {
                Type::MethodReturn | Type::Error => {
                    let waiting = header
                        .reply_serial()
                        .and_then(|serial| self.pending.lock().as_mut()?.remove(&serial));
                    if let Some(waiting) = waiting {
                        drop(waiting.send(message.clone()));
                    }
                }
                Type::Signal => self.carry_signal(&message).await,
                Type::MethodCall => {}
            }
        }
        self.close();
        self.end();
    }

    async fn answer(&self, call: Message) {
        let header = call.header();
        let reply = match policy::admits_call(&call) {
            true => self.forward(&call).await,
            false => Message::error(&header, DENIED)
                .and_then(|reply| reply.build(&("only the Secret Service is relayed".to_owned(),))),
        };
        let reply = match reply {
            Ok(reply) => reply,
            Err(error) => {
                match Message::error(&header, FAILED)
                    .and_then(|reply| reply.build(&(error.to_string(),)))
                {
                    Ok(reply) => reply,
                    Err(error) => {
                        tracing::warn!(%error, "failed to build a relayed error");
                        return;
                    }
                }
            }
        };
        self.track_session(&call, &reply);
        if header.primary().flags().contains(Flags::NoReplyExpected) {
            return;
        }
        if let Err(error) = self.relayed.send(&reply).await {
            tracing::debug!(%error, "failed to relay a reply");
        }
    }

    async fn forward(&self, call: &Message) -> zbus::Result<Message> {
        let header = call.header();
        let (Some(path), Some(interface), Some(member)) =
            (header.path(), header.interface(), header.member())
        else {
            return Err(zbus::Error::MissingField);
        };
        let request = body::carry(
            Message::method_call(path.clone(), member.clone())?
                .interface(interface.clone())?
                .destination(BUS_NAME)?,
            call,
        )?;

        let serial = request.primary_header().serial_num();
        let (waiting, answered) = oneshot::channel();
        self.pending
            .lock()
            .as_mut()
            .ok_or_else(closed)?
            .insert(serial, waiting);
        if let Err(error) = self.keyring.send(&request).await {
            if let Some(pending) = self.pending.lock().as_mut() {
                pending.remove(&serial);
            }
            return Err(error);
        }
        let answer = answered.await.map_err(|_| closed())?;

        let answered_header = answer.header();
        let reply = match answered_header.error_name() {
            Some(name) => Message::error(&header, name.clone())?,
            None => Message::method_return(&header)?,
        };
        body::carry(reply, &answer)
    }

    async fn carry_signal(&self, signal: &Message) {
        let header = signal.header();
        if header
            .member()
            .is_some_and(|member| member.as_str() == NAME_OWNER_CHANGED)
            && let Some(change) = NameOwnerChanged::from_message(signal.clone())
            && let Ok(args) = change.args()
            && args.name().as_str() == BUS_NAME
        {
            *self.owner.lock() = args
                .new_owner()
                .as_ref()
                .map(|owner| OwnedUniqueName::from(owner.to_owned()));
            return;
        }

        let from_keyring = self.owner.lock().as_ref().is_some_and(|owner| {
            header
                .sender()
                .is_some_and(|sender| sender.as_str() == owner.as_str())
        });
        if !from_keyring || !policy::admits_signal(signal) {
            return;
        }
        let (Some(path), Some(interface), Some(member)) =
            (header.path(), header.interface(), header.member())
        else {
            return;
        };
        let carried = Message::signal(path.clone(), interface.clone(), member.clone())
            .and_then(|built| body::carry(built, signal));
        match carried {
            Ok(carried) => {
                if let Err(error) = self.relayed.send(&carried).await {
                    tracing::debug!(%error, "failed to relay a keyring signal");
                }
            }
            Err(error) => tracing::warn!(%error, "failed to rebuild a keyring signal"),
        }
    }

    fn track_session(&self, call: &Message, reply: &Message) {
        let header = call.header();
        if reply.header().message_type() != Type::MethodReturn {
            return;
        }
        let Some(client) = header
            .sender()
            .map(|client| OwnedUniqueName::from(client.to_owned()))
        else {
            return;
        };
        let interface = header.interface().map(|name| name.as_str());
        let member = header.member().map(|name| name.as_str());
        match (interface, member) {
            (Some(SERVICE_INTERFACE), Some(OPEN_SESSION)) => {
                match reply.body().deserialize::<(OwnedValue, OwnedObjectPath)>() {
                    Ok((_, session)) => {
                        self.sessions
                            .lock()
                            .entry(client)
                            .or_default()
                            .push(session);
                    }
                    Err(error) => tracing::debug!(%error, "unreadable relayed session"),
                }
            }
            (Some(SESSION_INTERFACE), Some(CLOSE)) => {
                let Some(session) = header.path() else {
                    return;
                };
                let mut sessions = self.sessions.lock();
                if let Some(open) = sessions.get_mut(&client) {
                    open.retain(|kept| kept.as_str() != session.as_str());
                    if open.is_empty() {
                        sessions.remove(&client);
                    }
                }
            }
            _ => {}
        }
    }

    fn departed(self: &Arc<Self>, signal: &Message) {
        let Some(change) = NameOwnerChanged::from_message(signal.clone()) else {
            return;
        };
        let Ok(args) = change.args() else {
            return;
        };
        let BusName::Unique(client) = args.name() else {
            return;
        };
        if args.new_owner().is_some() {
            return;
        }
        let Some(sessions) = self
            .sessions
            .lock()
            .remove(&OwnedUniqueName::from(client.to_owned()))
        else {
            return;
        };
        let relay = Arc::clone(self);
        self.relayed
            .executor()
            .spawn(
                async move {
                    for session in sessions {
                        let closed = relay
                            .keyring
                            .call_method(
                                Some(BUS_NAME),
                                session.as_str(),
                                Some(SESSION_INTERFACE),
                                CLOSE,
                                &(),
                            )
                            .await;
                        if let Err(error) = closed {
                            tracing::debug!(%error, "failed to close a relayed session");
                        }
                    }
                },
                "rikka-secrets-relay-close",
            )
            .detach();
    }
}

fn closed() -> zbus::Error {
    zbus::Error::Failure("the relay closed".to_owned())
}

fn keyring_signals() -> zbus::Result<MatchRule<'static>> {
    Ok(MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(BUS_NAME)?
        .path_namespace(SERVICE_PATH)?
        .build())
}

fn owner_changes() -> zbus::Result<MatchRule<'static>> {
    Ok(name_owner_changes()?.arg(0, BUS_NAME)?.build())
}

fn departures() -> zbus::Result<MatchRule<'static>> {
    Ok(name_owner_changes()?.build())
}

fn name_owner_changes() -> zbus::Result<zbus::match_rule::Builder<'static>> {
    MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(DAEMON)?
        .interface(DAEMON)?
        .member(NAME_OWNER_CHANGED)
}
