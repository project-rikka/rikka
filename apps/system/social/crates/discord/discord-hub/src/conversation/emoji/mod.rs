pub mod catalogue;

use discord_core::Emoji;
use rikka_app::prelude::*;

use crate::chat::Chat;
use crate::conversation::overlay::PickerTarget;

const RECENT: usize = 24;
pub const CUSTOM: &str = "custom:";
const RECENTS: &str = "recent-emoji.json";

pub(crate) fn recent_key(emoji: &Emoji) -> String {
    match &emoji.id {
        Some(id) => format!("{CUSTOM}{id}"),
        None => emoji.name.clone(),
    }
}

pub(crate) fn recents_after(mut recents: Vec<String>, picked: &Emoji) -> Vec<String> {
    let key = recent_key(picked);
    recents.retain(|known| *known != key);
    recents.insert(0, key);
    recents.truncate(RECENT);
    recents
}

impl Chat {
    pub fn pick_emoji(&mut self, picker_target: &PickerTarget, emoji: &Emoji) {
        let recents = recents_after(self.conversation().overlay().recents().to_vec(), emoji);
        self.conversation_mut().overlay.remember(recents);
        self.save_recents();
        match picker_target {
            PickerTarget::Composer => self.insert_emoji(emoji),
            PickerTarget::Post => self.insert_post_emoji(emoji),
            PickerTarget::React(message) => {
                self.conversation_mut().overlay.close();
                self.react(message, emoji, true);
            }
        }
    }

    pub(crate) fn recall_recents(&mut self, key: &str) {
        if self.conversation().overlay().recents_of() == Some(key) {
            return;
        }
        let path = self.accounts().folder(key).join(RECENTS);
        let key = key.to_owned();
        spawn_blocking_keyed(
            "discord-recent-emoji",
            move || rikka_account_book::read_json::<Vec<String>>(&path),
            move |chat: &mut Chat, loaded: rikka_account_book::Result<Option<Vec<String>>>| {
                if chat.current_key() != Some(key.as_str()) {
                    skip_view();
                    return;
                }
                let recents = loaded
                    .inspect_err(|error| tracing::debug!("failed to read recent emoji: {error}"))
                    .ok()
                    .flatten()
                    .unwrap_or_default();
                chat.conversation_mut().overlay.recall(&key, recents);
            },
        );
    }

    fn save_recents(&mut self) {
        let overlay = self.conversation().overlay();
        let Some(key) = overlay.recents_of() else {
            return;
        };
        let path = self.accounts().folder(key).join(RECENTS);
        let recents = overlay.recents().to_vec();
        spawn_blocking(
            move || rikka_account_book::write_private_json(&path, &recents),
            |saved: rikka_account_book::Result<()>| {
                if let Err(error) = saved {
                    tracing::debug!("failed to save recent emoji: {error}");
                }
                skip_view();
            },
        );
    }
}
