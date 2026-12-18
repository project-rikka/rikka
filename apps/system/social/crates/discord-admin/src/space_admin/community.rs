use discord_core::{LOCALES, MAX_WELCOME_CHANNELS, SpaceId, SpaceSettings};
use discord_hub::account::LinkedAccount;
use discord_hub::chat::Chat;
use discord_hub::space_admin::SpaceAdmin;
use discord_hub::space_admin::overview::channels;
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::space_admin::overview::channel_combo;
use crate::space_admin::{hint, loading};

const LONGEST_DESCRIPTION: usize = 120;
const LONGEST_WELCOME: usize = 140;
const CHOICE: f32 = 260.0;

pub(super) fn view(admin: &SpaceAdmin, linked: &LinkedAccount, space: &SpaceId) -> Element {
    loading(&admin.settings, |edited| {
        let settings = &edited.draft;
        match edited.original.is_community() {
            true => enabled(admin, linked, space, settings),
            false => enabling(admin, linked, space),
        }
    })
}

fn enabling(admin: &SpaceAdmin, linked: &LinkedAccount, space: &SpaceId) -> Element {
    let text_channels = channels(linked, space, false);
    let ready = admin.community_rules.is_some() && admin.community_updates.is_some();
    column! {
        text(tr!("discord.community.title")).heading().semibold();
        hint(tr!("discord.community.hint"));
        section(
            tr!("discord.community.requirements"),
            column! {
                hint(tr!("discord.community.verification"));
                hint(tr!("discord.community.filter"));
            }
            .gap(Space::TIGHT)
            .fill_width(),
        );
        field(
            tr!("discord.community.rules-channel"),
            channel_combo(*admin.community_rules, text_channels.clone(), None, |admin, chosen| {
                admin.community_rules.set(chosen);
            }),
        );
        field(
            tr!("discord.community.updates-channel"),
            channel_combo(*admin.community_updates, text_channels, None, |admin, chosen| {
                admin.community_updates.set(chosen);
            }),
        );
        button(text(tr!("discord.community.enable")))
            .primary()
            .enabled(ready)
            .on_press(|chat: &mut Chat| chat.enable_community());
    }
    .gap(Space::NORMAL)
    .fill_width()
    .any()
}

fn enabled(
    admin: &SpaceAdmin,
    linked: &LinkedAccount,
    space: &SpaceId,
    settings: &SpaceSettings,
) -> Element {
    let text_channels = channels(linked, space, false);
    let locale_at = LOCALES.iter().position(|locale| *locale == settings.locale);
    column! {
        field(
            tr!("discord.community.rules-channel"),
            channel_combo(settings.rules_channel, text_channels.clone(), None, |admin, chosen| {
                admin.edit_settings(|settings| settings.rules_channel = chosen);
            }),
        );
        field(
            tr!("discord.community.updates-channel"),
            channel_combo(settings.updates_channel, text_channels, None, |admin, chosen| {
                admin.edit_settings(|settings| settings.updates_channel = chosen);
            }),
        );
        field(
            tr!("discord.community.locale"),
            combo(locale_at)
                .options(LOCALES.map(Label::from))
                .on_select(|admin: &mut SpaceAdmin, at: usize| {
                    let locale = LOCALES[at.min(LOCALES.len() - 1)].to_owned();
                    admin.edit_settings(|settings| settings.locale = locale);
                })
                .width(CHOICE),
        );
        text(tr!("discord.community.description")).caption().semibold().muted();
        text_field(&admin.docs.description)
            .max_len(LONGEST_DESCRIPTION)
            .on_change(|admin: &mut SpaceAdmin| {
                let description = Some(admin.docs.description.text().trim().to_owned()).filter(|text| !text.is_empty());
                admin.edit_settings(|settings| settings.description = description);
            })
            .fill_width();
        hint(tr!("discord.community.description-hint"));
        section(
            tr!("discord.community.disable-title"),
            column! {
                hint(tr!("discord.community.disable-hint"));
                button(text(tr!("discord.community.disable")))
                    .danger()
                    .on_press(|chat: &mut Chat| chat.ask_disable_community());
            }
            .gap(Space::SNUG)
            .fill_width(),
        );
    }
    .gap(Space::NORMAL)
    .fill_width()
    .any()
}

pub(super) fn welcome(admin: &SpaceAdmin, linked: &LinkedAccount, space: &SpaceId) -> Element {
    let text_channels = channels(linked, space, false);
    loading(&admin.welcome, |edited| {
        let screen = &edited.draft;
        let rows = screen.channels.iter().enumerate().map(|(at, entry)| {
            let docs = &admin.docs.welcome_channels[at];
            row! {
                channel_combo(Some(entry.channel), text_channels.clone(), None, move |admin, chosen| {
                    if let Some(channel) = chosen {
                        admin.edit_welcome(|screen| screen.channels[at].channel = channel);
                    }
                });
                text_field(docs)
                    .placeholder(tr!("discord.community.welcome-channel-hint"))
                    .max_len(50)
                    .on_change(move |admin: &mut SpaceAdmin| {
                        let description = admin.docs.welcome_channels[at].text();
                        admin.edit_welcome(|screen| screen.channels[at].description = description);
                    })
                    .grow(1.0);
                button(icon(MaterialSymbol::CLOSE).extent(Length::px(14.0)))
                    .ghost()
                    .small()
                    .on_press(move |admin: &mut SpaceAdmin| admin.remove_welcome(at));
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .fill_width()
            .any()
        });
        let first = text_channels.first().map(|(id, _)| *id);
        column! {
            field(
                tr!("discord.community.welcome-enable"),
                switch(screen.enabled).on_toggle(|admin: &mut SpaceAdmin, on: bool| {
                    admin.edit_welcome(|screen| screen.enabled = on);
                }),
            );
            text(tr!("discord.community.welcome-description")).caption().semibold().muted();
            text_field(&admin.docs.welcome_description)
                .max_len(LONGEST_WELCOME)
                .on_change(|admin: &mut SpaceAdmin| {
                    let description = admin.docs.welcome_description.text();
                    admin.edit_welcome(|screen| screen.description = description);
                })
                .fill_width();
            text(tr!("discord.community.welcome-channels")).caption().semibold().muted();
            column_of(rows).gap(Space::SNUG).fill_width();
            button(text(tr!("discord.community.welcome-add")))
                .secondary()
                .small()
                .enabled(screen.channels.len() < MAX_WELCOME_CHANNELS && first.is_some())
                .on_press(move |admin: &mut SpaceAdmin| {
                    if let Some(channel) = first {
                        admin.add_welcome(channel);
                    }
                });
        }
        .gap(Space::SNUG)
        .fill_width()
        .any()
    })
}
