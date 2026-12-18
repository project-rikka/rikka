use discord_core::Webhook;
use rikka_app::prelude::*;

use crate::channel_admin::ChannelAdmin;
use crate::chat::Chat;

impl Chat {
    pub fn create_channel_hook(&mut self) {
        let Some((key, channel)) = self.channel_target() else {
            return;
        };
        let name = tr!("discord.admin.webhook-default-name").to_string();
        self.act(
            &key,
            move |client| {
                let name = name.clone();
                async move { client.create_webhook(&channel, &name).await }
            },
            move |chat: &mut Chat, hook: Webhook| {
                if let Some(admin) = chat.channel_admin_for(channel) {
                    admin.change_hooks(|hooks| hooks.push(hook.clone()));
                }
            },
        );
    }

    pub fn delete_channel_hook(&mut self, hook: &discord_core::WebhookId) {
        let Some((key, channel)) = self.channel_target() else {
            return;
        };
        let hook = *hook;
        self.act(
            &key,
            move |client| async move { client.delete_webhook(&hook).await },
            move |chat: &mut Chat, ()| {
                if let Some(admin) = chat.channel_admin_for(channel) {
                    admin.change_hooks(|hooks| hooks.retain(|known| known.id != hook));
                }
            },
        );
    }
}

impl ChannelAdmin {
    fn change_hooks(&mut self, change: impl FnOnce(&mut Vec<Webhook>)) {
        if let Some(Ok(mut hooks)) = (*self.hooks).clone() {
            change(&mut hooks);
            self.hooks.set(Some(Ok(hooks)));
        }
    }
}
