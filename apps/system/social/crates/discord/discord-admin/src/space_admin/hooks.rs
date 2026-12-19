use discord_core::{Integration, SpaceId, Webhook};
use discord_hub::account::LinkedAccount;
use discord_hub::chat::Chat;
use discord_hub::menus::APP_DIRECTORY;
use discord_hub::space_admin::SpaceAdmin;
use discord_hub::space_admin::overview::channels;
use discord_parts::pictures;
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::space_admin::loading;
use crate::space_admin::overview::channel_combo;

const LONGEST_NAME: usize = 80;

pub(super) fn view(admin: &SpaceAdmin, linked: &LinkedAccount, space: &SpaceId) -> Element {
    let hooks = loading(&admin.hooks, |hooks| {
        column_of(hooks.iter().filter(|hook| hook.incoming).map(|hook| {
            match admin.hook.as_ref().filter(|edited| edited.id == hook.id) {
                Some(edited) => hook_editor(admin, linked, space, edited),
                None => hook_row(linked, hook),
            }
        }))
        .gap(Space::SNUG)
        .fill_width()
        .any()
    });
    let integrations = loading(&admin.integrations, |integrations| {
        column_of(integrations.iter().map(integration_row))
            .gap(Space::SNUG)
            .fill_width()
            .any()
    });
    column! {
        section(
            tr!("discord.admin.webhooks"),
            column! {
                button(text(tr!("discord.admin.new-webhook")))
                    .primary()
                    .small()
                    .on_press(|chat: &mut Chat| chat.create_webhook());
                hooks;
            }
            .gap(Space::SNUG)
            .fill_width(),
        );
        section(
            tr!("discord.admin.apps"),
            column! {
                integrations;
                button(text(tr!("discord.menu.app-directory")))
                    .secondary()
                    .small()
                    .on_press(|chat: &mut Chat| chat.open_page(APP_DIRECTORY));
            }
            .gap(Space::SNUG)
            .fill_width(),
        );
    }
    .gap(Space::LOOSE)
    .fill_width()
    .any()
}

fn hook_row(linked: &LinkedAccount, hook: &Webhook) -> Element {
    let channel = hook
        .channel
        .and_then(|channel| linked.channel(&channel))
        .map(|channel| format!("# {}", channel.name))
        .unwrap_or_default();
    let edited = hook.clone();
    card(
        row! {
            pictures::face(hook.avatar.as_ref(), &hook.name, 36.0);
            column! {
                text(hook.name.clone()).label().semibold().no_wrap();
                text(channel).caption().muted().no_wrap();
            }
            .gap(Space::HAIR)
            .grow(1.0)
            .min_width(0.0);
            button(text(tr!("discord.admin.edit")))
                .ghost()
                .small()
                .on_press(move |admin: &mut SpaceAdmin| admin.edit_hook(&edited));
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width(),
    )
    .any()
}

fn hook_editor(
    admin: &SpaceAdmin,
    linked: &LinkedAccount,
    space: &SpaceId,
    hook: &Webhook,
) -> Element {
    let url = hook.url.clone().unwrap_or_default();
    let id = hook.id;
    card(
        column! {
            row! {
                pictures::face(hook.avatar.as_ref(), &hook.name, 48.0);
                button(text(tr!("discord.admin.upload")))
                    .secondary()
                    .small()
                    .on_press(move |chat: &mut Chat| chat.pick_hook_avatar());
            }
            .gap(Space::SNUG)
            .align_items(Align::Center);
            text(tr!("discord.admin.webhook-name")).caption().semibold().muted();
            text_field(&admin.docs.hook_name).max_len(LONGEST_NAME).fill_width();
            field(
                tr!("discord.admin.webhook-channel"),
                channel_combo(hook.channel, channels(linked, space, false), None, |admin, chosen| {
                    if let Some(mut hook) = (*admin.hook).clone() {
                        hook.channel = chosen;
                        admin.hook.set(Some(hook));
                    }
                }),
            );
            row! {
                button(text(tr!("discord.admin.webhook-copy-url")))
                    .secondary()
                    .small()
                    .enabled(!url.is_empty())
                    .on_press(move || {
                        set_text_of(Selection::Clipboard, &url);
                        skip_view();
                    });
                button(text(tr!("discord.admin.webhook-delete")))
                    .danger()
                    .small()
                    .on_press(move |chat: &mut Chat| chat.ask_delete_hook(&id));
                spacer().grow(1.0);
                button(text(tr!("discord.manage.cancel")))
                    .ghost()
                    .small()
                    .on_press(|admin: &mut SpaceAdmin| admin.hook.set(None));
                button(text(tr!("discord.manage.save")))
                    .primary()
                    .small()
                    .on_press(|chat: &mut Chat| chat.save_hook(None));
            }
            .gap(Space::SNUG)
            .fill_width();
        }
        .gap(Space::SNUG)
        .fill_width(),
    )
    .any()
}

fn integration_row(integration: &Integration) -> Element {
    let id = integration.id;
    let kind = match integration.application.as_deref() {
        Some(application) if application != integration.name => {
            format!("{} · {}", integration.kind, application)
        }
        _ => integration.kind.clone(),
    };
    card(
        row! {
            pictures::face(integration.icon.as_ref(), &integration.name, 36.0);
            column! {
                text(integration.name.clone()).label().semibold().no_wrap();
                text(kind).caption().muted().no_wrap();
                if let Some(creator) = &integration.creator {
                    text(tr!("discord.admin.added-by", name = creator.name())).caption().muted().no_wrap();
                }
            }
            .gap(Space::HAIR)
            .grow(1.0)
            .min_width(0.0);
            button(text(tr!("discord.admin.remove")))
                .danger()
                .small()
                .on_press(move |chat: &mut Chat| chat.ask_remove_integration(&id));
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width(),
    )
    .any()
}
