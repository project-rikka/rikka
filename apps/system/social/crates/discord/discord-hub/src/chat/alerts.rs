use discord_core::{ChannelId, MessageId, Notice, SpaceId};
use rikka_app::prelude::*;
use rikka_notify::Invoked;
use social_kit::{Address, Alert, AlertKind, Opening};

use crate::account::{Location, Scope};
use crate::chat::Chat;
use crate::notices::{NotificationTarget, desktop, worth};
use crate::surface::SERVICE;

const EVENTS: &str = "discord-notice-events";

pub(crate) struct Sent {
    channel: ChannelId,
    message: MessageId,
}

impl Chat {
    pub(crate) fn listen_for_notices(&mut self) {
        let events = self.notices.notifications().events();
        stream_keyed(
            EVENTS,
            events,
            |chat: &mut Chat, event: rikka_notify::Event| {
                chat.notice_event(event);
            },
        );
    }

    pub fn focused(&mut self, focused: bool) {
        self.focused = focused;
        if !focused {
            self.push_to_talk(false);
        }
        skip_view();
    }

    pub fn notice(&mut self, key: &str, notice: Notice) {
        self.record(key, &notice);
        let Some(linked) = self.linked(key) else {
            return;
        };
        let channel = notice.message.channel;
        let looking = self.focused
            && self.views.values().any(|view| {
                view.current.as_deref() == Some(key)
                    && view
                        .navigation()
                        .is_some_and(|navigation| navigation.location().channel == Some(channel))
            });
        if self.quiet || !worth(self.preferences.alerts(), &notice, looking) {
            return;
        }
        let space = notice.space.as_ref();
        let author = linked.display_name(space, &notice.message.author);
        let title = match linked.channel(&channel) {
            Some(channel_info) if channel_info.space.is_some() => {
                let place = space
                    .and_then(|space| linked.space(space))
                    .map(|space| space.name.clone())
                    .unwrap_or_default();
                format!("{author} (#{}, {place})", channel_info.name)
            }
            Some(channel_info) if !channel_info.name.is_empty() => {
                format!("{author} ({})", channel_info.name)
            }
            _ => author,
        };
        let body = notice.message.plain_text();
        let shown = desktop(title, body, tr!("discord.notice.open").to_string());
        let notifications = self.notices.notifications().clone();
        let opens = NotificationTarget {
            key: key.to_owned(),
            channel,
        };
        spawn(
            async move { notifications.notify(&shown).await },
            move |chat: &mut Chat, sent: rikka_notify::Result<rikka_notify::Id>| {
                skip_view();
                match sent {
                    Ok(id) => chat.notices.shown(id, opens.clone()),
                    Err(error) => tracing::warn!("failed to show notification: {error}"),
                }
            },
        );
    }

    fn notice_event(&mut self, event: rikka_notify::Event) {
        let Some(Invoked {
            shown: opens,
            token,
            ..
        }) = self.notices.settle(event)
        else {
            skip_view();
            return;
        };
        if let Some(token) = token {
            request_window(WindowRequest::Activate(token));
        }
        let space = self
            .linked(&opens.key)
            .and_then(|linked| linked.channel(&opens.channel))
            .and_then(|channel| channel.space);
        self.opener.open(
            SERVICE.slug,
            Opening::Address(Address::new(
                Some(opens.key.clone()),
                channel_url(space.as_ref(), &opens.channel),
            )),
        );
    }

    pub fn record(&mut self, key: &str, notice: &Notice) {
        let Some(linked) = self.linked(key) else {
            return;
        };
        let message = &notice.message;
        let space = notice.space.as_ref();
        let author = linked.display_name(space, &message.author);
        let place = linked
            .channel(&message.channel)
            .map(|channel| linked.channel_title(channel))
            .unwrap_or_default();
        let body = message.plain_text();
        let alert = Alert {
            service: SERVICE.slug,
            account: key.to_owned(),
            id: message.id.get().to_string(),
            kind: match (space, message.mentions_me) {
                (None, _) => AlertKind::Message,
                (Some(_), true) => AlertKind::Mention,
                (Some(_), false) => AlertKind::Reply,
            },
            title: match place.is_empty() {
                true => author,
                false => format!("{author} · {place}"),
            },
            body,
            picture: message
                .author
                .avatar
                .as_ref()
                .map(|picture| picture.url_for_size(crate::surface::PICTURE)),
            at: message.at,
            unread: true,
            address: Address::new(Some(key.to_owned()), channel_url(space, &message.channel)),
        };
        let id = alert.id.clone();
        if self.alerts.push(alert) {
            self.alerted_messages.insert(
                id,
                Sent {
                    channel: message.channel,
                    message: message.id,
                },
            );
            self.forget_unalerted_messages();
            self.alerted.changed();
        }
    }

    pub(crate) fn forget_unalerted_messages(&mut self) {
        let alerts = &self.alerts;
        self.alerted_messages
            .retain(|id, _| alerts.iter().any(|alert| &alert.id == id));
    }

    pub(crate) fn read_in_channel(&self, alert: &Alert) -> bool {
        let Some(sent) = self.alerted_messages.get(&alert.id) else {
            return false;
        };
        self.linked(&alert.account)
            .and_then(|linked| linked.last_read(&sent.channel))
            .is_some_and(|last| *last >= sent.message)
    }
}

pub(crate) fn channel_url(space: Option<&SpaceId>, channel: &ChannelId) -> String {
    crate::surface::location_url(&Location {
        scope: space.map_or(Scope::Home, |space| Scope::Space(*space)),
        channel: Some(*channel),
    })
}
