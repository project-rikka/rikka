use std::sync::Arc;

use discord_core::{ChannelId, Message};
use rikka_app::prelude::*;

use crate::chat::Chat;
use crate::conversation::overlay::{Listing, Shown};

impl Chat {
    pub fn show_pins(&mut self) {
        let Some((key, channel)) = self.conversation().shown().cloned() else {
            return;
        };
        let overlay = &mut self.conversation_mut().overlay;
        if matches!(*overlay.shown, Some(Shown::Pins)) {
            overlay.close();
            return;
        }
        overlay.pins.set(Listing::Loading);
        overlay.shown.set(Some(Shown::Pins));
        let Some(client) = self.linked(&key).map(|linked| linked.client().clone()) else {
            return;
        };
        let channel_id = channel;
        spawn_keyed(
            ("discord-pins", key.clone(), channel),
            async move { client.pinned(&channel_id).await },
            move |chat: &mut Chat, pinned: discord_core::Result<Vec<Message>>| {
                chat.on_pins_loaded(&key, &channel, pinned);
            },
        );
    }

    pub(crate) fn on_pins_loaded(
        &mut self,
        key: &str,
        channel: &ChannelId,
        pinned: discord_core::Result<Vec<Message>>,
    ) {
        if self
            .conversation()
            .shown()
            .is_none_or(|(shown, at)| shown != key || at != channel)
        {
            return;
        }
        let listing = match pinned {
            Ok(messages) => Listing::Ready(messages.into_iter().map(Arc::new).collect()),
            Err(error) => Listing::Failed(error.to_string()),
        };
        self.conversation_mut().overlay.pins.set(listing);
    }
}
