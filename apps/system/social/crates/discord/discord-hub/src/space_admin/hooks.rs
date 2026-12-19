use discord_core::{ChannelId, ImageUpload, Webhook};
use rikka_app::prelude::*;

use crate::chat::Chat;
use crate::manage::{Prompt, pick_icon};
use crate::space_admin::SpaceAdmin;

impl SpaceAdmin {
    pub fn edit_hook(&mut self, hook: &Webhook) {
        self.docs.hook_name.reset(&hook.name);
        self.hook.set(Some(hook.clone()));
    }

    fn change_hooks(&mut self, change: impl FnOnce(&mut Vec<Webhook>)) {
        if let Some(Ok(mut hooks)) = (*self.hooks).clone() {
            change(&mut hooks);
            self.hooks.set(Some(Ok(hooks)));
        }
    }
}

impl Chat {
    pub(super) fn load_hooks(&mut self) {
        self.fetch(
            |client, space| async move { client.space_webhooks(&space).await },
            |admin, hooks| admin.hooks.set(Some(hooks)),
        );
    }

    pub(super) fn load_integrations(&mut self) {
        self.fetch(
            |client, space| async move { client.integrations(&space).await },
            |admin, integrations| admin.integrations.set(Some(integrations)),
        );
    }

    pub fn create_webhook(&mut self) {
        let Some((key, space)) = self.admin_target() else {
            return;
        };
        let Some(channel) = self.linked(&key).and_then(|linked| {
            super::overview::channels(linked, &space, false)
                .first()
                .map(|(id, _)| *id)
        }) else {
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
                if let Some(admin) = chat.admin_for(space) {
                    admin.edit_hook(&hook);
                    admin.change_hooks(|hooks| hooks.push(hook.clone()));
                }
            },
        );
    }

    pub fn pick_hook_avatar(&mut self) {
        let parent = window_identifier();
        spawn_blocking(
            move || pick_icon(parent),
            |chat: &mut Chat, picked: Result<Option<ImageUpload>, String>| match picked {
                Ok(Some(image)) => chat.save_hook(Some(image)),
                Ok(None) => {}
                Err(error_message) => chat.manage_failed(error_message),
            },
        );
    }

    pub fn save_hook(&mut self, avatar: Option<ImageUpload>) {
        let Some((key, space)) = self.admin_target() else {
            return;
        };
        let admin = self.space_admin();
        let Some(hook) = admin.hook.as_ref().cloned() else {
            return;
        };
        let Some(channel): Option<ChannelId> = hook.channel else {
            return;
        };
        let name = admin.docs.hook_name.text();
        let id = hook.id;
        let avatar = avatar.map(Some);
        let closes = avatar.is_none();
        self.act(
            &key,
            move |client| {
                let (name, avatar) = (name.clone(), avatar.clone());
                async move { client.edit_webhook(&id, &name, &channel, avatar).await }
            },
            move |chat: &mut Chat, saved: Webhook| {
                let Some(admin) = chat.admin_for(space) else {
                    return;
                };
                admin.change_hooks(|hooks| {
                    if let Some(known) = hooks.iter_mut().find(|known| known.id == saved.id) {
                        *known = saved.clone();
                    }
                });
                admin.hook.set((!closes).then_some(saved));
            },
        );
    }

    pub fn ask_delete_hook(&mut self, hook: &discord_core::WebhookId) {
        let Some((key, space)) = self.admin_target() else {
            return;
        };
        let hook = *hook;
        self.confirm(
            Prompt {
                title: tr!("discord.admin.webhook-delete").to_string(),
                body: tr!("discord.admin.webhook-delete-body").to_string(),
                accept: tr!("discord.manage.delete").to_string(),
            },
            move |chat: &mut Chat| {
                chat.act(
                    &key,
                    move |client| async move { client.delete_webhook(&hook).await },
                    move |chat: &mut Chat, ()| {
                        if let Some(admin) = chat.admin_for(space) {
                            admin.hook.set(None);
                            admin.change_hooks(|hooks| hooks.retain(|known| known.id != hook));
                        }
                    },
                );
            },
        );
    }

    pub fn ask_remove_integration(&mut self, integration: &discord_core::IntegrationId) {
        let Some((key, space)) = self.admin_target() else {
            return;
        };
        let integration = *integration;
        self.confirm(
            Prompt {
                title: tr!("discord.admin.integration-remove").to_string(),
                body: tr!("discord.admin.integration-remove-body").to_string(),
                accept: tr!("discord.admin.remove").to_string(),
            },
            move |chat: &mut Chat| {
                chat.act(
                    &key,
                    move |client| async move { client.remove_integration(&space, &integration).await },
                    |chat: &mut Chat, ()| chat.load_integrations(),
                );
            },
        );
    }
}
