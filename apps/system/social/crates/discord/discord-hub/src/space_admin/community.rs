use discord_core::{
    COMMUNITY, ContentFilter, SpaceEdit, SpaceId, SpaceSettings, VerificationLevel,
    WELCOME_SCREEN_ENABLED, WelcomeChannel, WelcomeScreen,
};
use rikka_app::prelude::*;

use crate::chat::Chat;
use crate::manage::Prompt;
use crate::space_admin::{Edited, SpaceAdmin};

impl SpaceAdmin {
    pub fn edit_welcome(&mut self, change: impl FnOnce(&mut WelcomeScreen)) {
        if let Some(Ok(mut edited)) = (*self.welcome).clone() {
            change(&mut edited.draft);
            self.welcome.set(Some(Ok(edited)));
            self.warned.set(false);
        }
    }

    pub fn add_welcome(&mut self, channel: discord_core::ChannelId) {
        self.edit_welcome(|screen| {
            screen.channels.push(WelcomeChannel {
                channel,
                description: String::new(),
                emoji: None,
            });
        });
        self.sync_welcome_docs();
    }

    pub fn remove_welcome(&mut self, at: usize) {
        self.edit_welcome(|screen| {
            if at < screen.channels.len() {
                screen.channels.remove(at);
            }
        });
        self.sync_welcome_docs();
    }

    pub(super) fn sync_welcome_docs(&mut self) {
        let Some(Ok(edited)) = self.welcome.as_ref() else {
            return;
        };
        let screen = edited.draft.clone();
        self.docs.welcome_description.reset(&screen.description);
        for (at, docs) in self.docs.welcome_channels.iter_mut().enumerate() {
            docs.reset(
                screen
                    .channels
                    .get(at)
                    .map_or("", |entry| entry.description.as_str()),
            );
        }
    }
}

impl Chat {
    pub(super) fn load_welcome(&mut self) {
        let enabled = self
            .admin_target()
            .and_then(|(key, space)| {
                self.linked(&key)?
                    .space(&space)
                    .map(|known| known.has(WELCOME_SCREEN_ENABLED))
            })
            .unwrap_or(false);
        self.fetch(
            move |client, space| async move { client.welcome_screen(&space, enabled).await },
            |admin, screen| {
                admin.welcome.set(Some(screen.map(Edited::new)));
                admin.sync_welcome_docs();
            },
        );
    }

    pub(super) fn save_welcome(&mut self) {
        self.save_edited(
            |admin| &mut admin.welcome,
            |client, space, screen: WelcomeScreen| async move {
                client.save_welcome_screen(&space, &screen).await
            },
        );
    }

    pub fn enable_community(&mut self) {
        let Some((key, space)) = self.admin_target() else {
            return;
        };
        let admin = self.space_admin();
        let (Some(rules), Some(updates)) = (*admin.community_rules, *admin.community_updates)
        else {
            return;
        };
        let Some(settings) = admin.settings_original().cloned() else {
            return;
        };
        let edits = vec![
            SpaceEdit::Features(settings.with_feature(COMMUNITY, true)),
            SpaceEdit::Verification(at_least_low(settings.verification)),
            SpaceEdit::ContentFilter(ContentFilter::AllMembers),
            SpaceEdit::RulesChannel(Some(rules)),
            SpaceEdit::UpdatesChannel(Some(updates)),
        ];
        self.community_edit(&key, space, edits);
    }

    pub fn ask_disable_community(&mut self) {
        let Some((key, space)) = self.admin_target() else {
            return;
        };
        let Some(settings) = self.space_admin().settings_original().cloned() else {
            return;
        };
        self.confirm(
            Prompt {
                title: tr!("discord.community.disable-title").to_string(),
                body: tr!("discord.community.disable-hint").to_string(),
                accept: tr!("discord.community.disable").to_string(),
            },
            move |chat: &mut Chat| {
                let edits = vec![SpaceEdit::Features(settings.with_feature(COMMUNITY, false))];
                chat.community_edit(&key, space, edits);
            },
        );
    }

    fn community_edit(&mut self, key: &str, space: SpaceId, edits: Vec<SpaceEdit>) {
        self.act(
            key,
            move |client| {
                let edits = edits.clone();
                async move { client.edit_space(&space, edits).await }
            },
            move |chat: &mut Chat, settings: SpaceSettings| {
                if let Some(admin) = chat.admin_for(space) {
                    admin.settings_changed(settings, |draft, saved| {
                        draft.features = saved.features.clone();
                        draft.verification = saved.verification;
                        draft.content_filter = saved.content_filter;
                        draft.rules_channel = saved.rules_channel;
                        draft.updates_channel = saved.updates_channel;
                    });
                }
            },
        );
    }
}

fn at_least_low(level: VerificationLevel) -> VerificationLevel {
    match level {
        VerificationLevel::None => VerificationLevel::Low,
        level => level,
    }
}
