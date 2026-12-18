use discord_core::{Channel, Update};
use rikka_app::prelude::*;

use crate::chat::Chat;

impl Chat {
    pub fn join_thread(&mut self, thread: &Channel) {
        let Some(key) = self.current_key().map(str::to_owned) else {
            return;
        };
        let Some(client) = self.linked(&key).map(|linked| linked.client().clone()) else {
            return;
        };
        let mut joined = thread.clone();
        if let Some(about) = joined.thread.as_mut() {
            about.joined = true;
        }
        let id = thread.id;
        spawn(
            async move { client.join_thread(&id, true).await },
            move |chat: &mut Chat, done: discord_core::Result<()>| match done {
                Ok(()) => {
                    if let Some(linked) = chat.linked_mut(&key) {
                        linked.apply(Update::Channel(joined.clone()));
                    }
                }
                Err(error) => chat.conversation_mut().complain(error.to_string()),
            },
        );
    }
}
