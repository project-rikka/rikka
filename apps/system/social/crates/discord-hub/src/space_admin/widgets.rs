use discord_core::{Template, VANITY_URL, Vanity, Widget};
use rikka_app::prelude::*;

use crate::chat::Chat;
use crate::manage::Prompt;
use crate::space_admin::{Edited, SpaceAdmin};

impl SpaceAdmin {
    pub fn edit_widget(&mut self, change: impl FnOnce(&mut Widget)) {
        if let Some(Ok(mut edited)) = (*self.widget).clone() {
            change(&mut edited.draft);
            self.widget.set(Some(Ok(edited)));
            self.warned.set(false);
        }
    }

    pub fn edit_vanity(&mut self, change: impl FnOnce(&mut Vanity)) {
        if let Some(Ok(mut edited)) = (*self.vanity).clone() {
            change(&mut edited.draft);
            self.vanity.set(Some(Ok(edited)));
            self.warned.set(false);
        }
    }
}

impl Chat {
    pub(super) fn load_widget(&mut self) {
        self.fetch(
            |client, space| async move { client.widget(&space).await },
            |admin, widget| admin.widget.set(Some(widget.map(Edited::new))),
        );
    }

    pub(super) fn load_templates(&mut self) {
        self.fetch(
            |client, space| async move { client.templates(&space).await },
            |admin, templates| admin.templates.set(Some(templates)),
        );
    }

    pub(super) fn load_vanity(&mut self) {
        let unlocked = self
            .admin_target()
            .and_then(|(key, space)| {
                self.linked(&key)
                    .and_then(|linked| linked.space(&space))
                    .map(|known| known.has(VANITY_URL))
            })
            .unwrap_or(false);
        if !unlocked {
            return;
        }
        self.fetch(
            |client, space| async move { client.vanity(&space).await },
            |admin, vanity| {
                if let Ok(loaded) = &vanity {
                    admin
                        .docs
                        .vanity
                        .reset(loaded.code.as_deref().unwrap_or_default());
                }
                admin.vanity.set(Some(vanity.map(Edited::new)));
            },
        );
    }

    pub(super) fn save_widget(&mut self) {
        self.save_edited(
            |admin| &mut admin.widget,
            |client, space, widget: Widget| async move { client.save_widget(&space, &widget).await },
        );
    }

    pub(super) fn save_vanity(&mut self) {
        self.save_edited(
            |admin| &mut admin.vanity,
            |client, space, vanity: Vanity| async move {
                client
                    .save_vanity(&space, vanity.code.as_deref().unwrap_or_default())
                    .await
            },
        );
    }

    pub fn create_template(&mut self) {
        let Some((key, space)) = self.admin_target() else {
            return;
        };
        let docs = &self.space_admin().docs;
        let (name, description) = (docs.template_name.text(), docs.template_description.text());
        if name.trim().is_empty() {
            return;
        }
        self.act(
            &key,
            move |client| {
                let (name, description) = (name.clone(), description.clone());
                async move { client.create_template(&space, &name, &description).await }
            },
            |chat: &mut Chat, _: Template| chat.load_templates(),
        );
    }

    pub fn sync_template(&mut self, code: &str) {
        let Some((key, space)) = self.admin_target() else {
            return;
        };
        let code = code.to_owned();
        self.act(
            &key,
            move |client| {
                let code = code.clone();
                async move { client.sync_template(&space, &code).await }
            },
            |chat: &mut Chat, _: Template| chat.load_templates(),
        );
    }

    pub fn ask_delete_template(&mut self, code: &str) {
        let Some((key, space)) = self.admin_target() else {
            return;
        };
        let code = code.to_owned();
        self.confirm(
            Prompt {
                title: tr!("discord.admin.template-delete").to_string(),
                body: tr!("discord.admin.template-delete-body").to_string(),
                accept: tr!("discord.manage.delete").to_string(),
            },
            move |chat: &mut Chat| {
                let code = code.clone();
                chat.act(
                    &key,
                    move |client| {
                        let code = code.clone();
                        async move { client.delete_template(&space, &code).await }
                    },
                    |chat: &mut Chat, ()| chat.load_templates(),
                );
            },
        );
    }
}
