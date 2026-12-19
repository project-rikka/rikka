use std::cmp::Reverse;

use discord_core::{Channel, ChannelId, MessageId, Update};
use rikka_app::prelude::*;

use crate::chat::Chat;
use crate::conversation::overlay::{Listing, Shown};

impl Chat {
    pub fn show_threads(&mut self) {
        let overlay = &mut self.conversation_mut().overlay;
        if matches!(*overlay.shown, Some(Shown::Threads)) {
            overlay.close();
            return;
        }
        overlay.shown.set(Some(Shown::Threads));
        let archived = *overlay.archived;
        self.load_threads(archived);
    }

    pub fn pick_thread_list(&mut self, archived: bool) {
        self.conversation_mut().overlay.show_archived(archived);
        self.load_threads(archived);
    }

    fn load_threads(&mut self, archived: bool) {
        let Some((key, channel)) = self.conversation().shown().cloned() else {
            return;
        };
        self.conversation_mut()
            .overlay
            .threads
            .set(Listing::Loading);
        let Some(client) = self.linked(&key).map(|linked| linked.client().clone()) else {
            return;
        };
        let channel_id = channel;
        spawn_keyed(
            ("discord-threads", key.clone(), channel),
            async move { client.threads(&channel_id, archived).await },
            move |chat: &mut Chat, threads: discord_core::Result<Vec<Channel>>| {
                chat.on_threads_loaded(&key, &channel, archived, threads);
            },
        );
    }

    pub(crate) fn on_threads_loaded(
        &mut self,
        key: &str,
        channel: &ChannelId,
        archived: bool,
        threads: discord_core::Result<Vec<Channel>>,
    ) {
        let location = self
            .conversation()
            .shown()
            .is_some_and(|(shown, at)| shown == key && at == channel);
        if !location || self.conversation().overlay().archived() != archived {
            return;
        }
        let listing = match threads {
            Ok(mut threads) => {
                threads.sort_by_key(|thread| Reverse(thread.last_activity));
                Listing::Ready(threads)
            }
            Err(error) => Listing::Failed(error.to_string()),
        };
        self.conversation_mut().overlay.threads.set(listing);
    }

    pub fn open_thread(&mut self, key: &str, thread: Channel) {
        let id = thread.id;
        if let Some(linked) = self.linked_mut(key)
            && linked.channel(&id).is_none()
        {
            linked.apply(Update::Channel(thread));
        }
        self.conversation_mut().overlay.close();
        self.open_channel(&id);
    }

    pub fn create_thread(&mut self, from: Option<MessageId>) {
        let Some((key, channel)) = self.conversation().shown().cloned() else {
            return;
        };
        let name = self
            .conversation()
            .overlay()
            .thread_name()
            .text()
            .trim()
            .to_owned();
        if name.is_empty() {
            return;
        }
        let Some(client) = self.linked(&key).map(|linked| linked.client().clone()) else {
            return;
        };
        self.conversation_mut().overlay.creating.set(true);
        spawn(
            async move { client.create_thread(&channel, from.as_ref(), &name).await },
            move |chat: &mut Chat, created: discord_core::Result<Channel>| {
                chat.thread_created(&key, created);
            },
        );
    }

    pub(crate) fn thread_created(&mut self, key: &str, created: discord_core::Result<Channel>) {
        self.conversation_mut().overlay.creating.set(false);
        match created {
            Ok(thread) => self.open_thread(key, thread),
            Err(error) => {
                self.conversation_mut().overlay.close();
                self.conversation_mut().complain(error.to_string());
            }
        }
    }
}
