use discord_core::UserId;
use rikka_app::prelude::*;

use crate::chat::Chat;
use crate::manage::Prompt;

impl Chat {
    pub(super) fn load_bans(&mut self) {
        self.fetch(
            |client, space| async move { client.bans(&space).await },
            |admin, bans| admin.bans.set(Some(bans)),
        );
    }

    pub fn ask_unban(&mut self, user: &UserId, name: &str) {
        let Some((key, space)) = self.admin_target() else {
            return;
        };
        let user = *user;
        self.confirm(
            Prompt {
                title: tr!("discord.admin.revoke-ban-title", name = name).to_string(),
                body: tr!("discord.admin.revoke-ban-body").to_string(),
                accept: tr!("discord.admin.revoke-ban").to_string(),
            },
            move |chat: &mut Chat| {
                chat.act(
                    &key,
                    move |client| async move { client.unban(&space, &user).await },
                    |chat: &mut Chat, ()| chat.load_bans(),
                );
            },
        );
    }
}
