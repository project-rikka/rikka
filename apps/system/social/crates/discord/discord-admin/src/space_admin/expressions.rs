use discord_core::{ExpressionSlots, Permissions, SpaceEmoji, SpaceId, SpaceSound, SpaceSticker};
use discord_hub::account::LinkedAccount;
use discord_hub::chat::Chat;
use discord_hub::space_admin::expressions::LONGEST_NAME;
use discord_hub::space_admin::{SpaceAdmin, Upload};
use discord_parts::pictures;
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::space_admin::{hint, loading};

const PREVIEW: f32 = 40.0;

fn tier(linked: &LinkedAccount, space: &SpaceId) -> u8 {
    linked.space(space).map_or(0, |known| known.premium_tier)
}

fn creator(user: Option<&discord_core::User>) -> Element {
    match user {
        Some(user) => text(user.name().to_owned())
            .caption()
            .muted()
            .no_wrap()
            .any(),
        None => spacer().any(),
    }
}

fn may_manage(linked: &LinkedAccount, space: &SpaceId) -> bool {
    linked
        .space(space)
        .is_some_and(|known| known.can(Permissions::MANAGE_GUILD_EXPRESSIONS))
}

pub(super) fn emoji(admin: &SpaceAdmin, linked: &LinkedAccount, space: &SpaceId) -> Element {
    let slots = ExpressionSlots::for_tier(tier(linked, space)).emoji;
    let manage = may_manage(linked, space);
    loading(&admin.emojis, |emojis| {
        let (animated, still): (Vec<&SpaceEmoji>, Vec<&SpaceEmoji>) =
            emojis.iter().partition(|emoji| emoji.animated);
        column! {
            hint(tr!("discord.admin.emoji-hint"));
            button(text(tr!("discord.admin.upload-emoji")))
                .primary()
                .on_press(|chat: &mut Chat| chat.upload_emoji());
            section(
                tr!("discord.admin.emoji-static", count = still.len() as i64, limit = i64::from(slots)),
                column_of(still.iter().map(|emoji| emoji_row(admin, emoji, manage))).gap(Space::TIGHT).fill_width(),
            );
            section(
                tr!("discord.admin.emoji-animated", count = animated.len() as i64, limit = i64::from(slots)),
                column_of(animated.iter().map(|emoji| emoji_row(admin, emoji, manage))).gap(Space::TIGHT).fill_width(),
            );
        }
        .gap(Space::LOOSE)
        .fill_width()
        .any()
    })
}

fn emoji_row(admin: &SpaceAdmin, emoji: &SpaceEmoji, manage: bool) -> Element {
    let id = emoji.id;
    let renaming = *admin.renaming == Some(id.get());
    let name = emoji.name.clone();
    row! {
        pictures::face(Some(&emoji.picture), &emoji.name, 32.0).radius(4.0);
        match renaming {
            true => text_field(&admin.docs.rename)
                .autofocus(true)
                .max_len(LONGEST_NAME)
                .on_submit(move |chat: &mut Chat| chat.rename_emoji(&id))
                .on_blur(|admin: &mut SpaceAdmin| admin.renaming.set(None))
                .grow(1.0)
                .any(),
            false => text(format!(":{}:", emoji.name)).label().grow(1.0).min_width(0.0).any(),
        };
        creator(emoji.creator.as_ref());
        if manage {
            button(text(tr!("discord.admin.rename")))
                .ghost()
                .small()
                .on_press(move |admin: &mut SpaceAdmin| {
                    admin.docs.rename.reset(&name);
                    admin.renaming.set(Some(id.get()));
                });
            button(icon(MaterialSymbol::DELETE).extent(Length::px(16.0)))
                .ghost()
                .small()
                .on_press(move |chat: &mut Chat| chat.ask_delete_emoji(&id));
        }
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .fill_width()
    .any()
}

pub(super) fn stickers(admin: &SpaceAdmin, linked: &LinkedAccount, space: &SpaceId) -> Element {
    let slots = ExpressionSlots::for_tier(tier(linked, space)).stickers;
    let manage = may_manage(linked, space);
    loading(&admin.stickers, |stickers| {
        column! {
            hint(tr!("discord.admin.sticker-hint"));
            if let Some(form) = upload_form(admin) {
                motion::unfold("form", form);
            } else {
                button(text(tr!("discord.admin.upload-sticker")))
                    .primary()
                    .enabled(stickers.len() < slots as usize)
                    .on_press(|chat: &mut Chat| chat.pick_sticker());
            }
            section(
                tr!("discord.admin.sticker-count", count = stickers.len() as i64, limit = i64::from(slots)),
                column_of(stickers.iter().map(|sticker| sticker_row(sticker, manage))).gap(Space::TIGHT).fill_width(),
            );
        }
        .gap(Space::LOOSE)
        .fill_width()
        .any()
    })
}

fn sticker_row(sticker: &SpaceSticker, manage: bool) -> Element {
    let id = sticker.id;
    let edited = sticker.clone();
    row! {
        pictures::face(Some(&sticker.picture), &sticker.name, PREVIEW).radius(4.0);
        column! {
            text(sticker.name.clone()).label().semibold().no_wrap();
            text(sticker.description.clone().unwrap_or_default()).caption().muted().no_wrap();
        }
        .gap(Space::HAIR)
        .grow(1.0)
        .min_width(0.0);
        text(sticker.tags.clone()).label();
        creator(sticker.creator.as_ref());
        if manage {
            button(text(tr!("discord.admin.edit")))
                .ghost()
                .small()
                .on_press(move |admin: &mut SpaceAdmin| admin.edit_sticker(&edited));
            button(icon(MaterialSymbol::DELETE).extent(Length::px(16.0)))
                .ghost()
                .small()
                .on_press(move |chat: &mut Chat| chat.ask_delete_sticker(&id));
        }
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .fill_width()
    .any()
}

pub(super) fn sounds(admin: &SpaceAdmin, linked: &LinkedAccount, space: &SpaceId) -> Element {
    let slots = ExpressionSlots::for_tier(tier(linked, space)).sounds;
    let manage = may_manage(linked, space);
    loading(&admin.sounds, |sounds| {
        column! {
            hint(tr!("discord.admin.sound-hint"));
            if let Some(form) = upload_form(admin) {
                motion::unfold("form", form);
            } else {
                button(text(tr!("discord.admin.upload-sound")))
                    .primary()
                    .enabled(sounds.len() < slots as usize)
                    .on_press(|chat: &mut Chat| chat.pick_sound());
            }
            section(
                tr!("discord.admin.sound-count", count = sounds.len() as i64, limit = i64::from(slots)),
                column_of(sounds.iter().map(|sound| sound_row(sound, manage))).gap(Space::TIGHT).fill_width(),
            );
        }
        .gap(Space::LOOSE)
        .fill_width()
        .any()
    })
}

fn sound_row(sound: &SpaceSound, manage: bool) -> Element {
    let id = sound.id;
    let edited = sound.clone();
    let url = sound.url.clone();
    row! {
        text(sound.emoji.as_ref().map(|emoji| emoji.name.clone()).unwrap_or_default()).label();
        text(sound.name.clone()).label().semibold().grow(1.0).min_width(0.0);
        text(format!("{}%", (sound.volume * 100.0).round() as i64)).caption().muted();
        creator(sound.creator.as_ref());
        button(icon(MaterialSymbol::PLAY_ARROW).extent(Length::px(16.0)))
            .ghost()
            .small()
            .on_press(move |chat: &mut Chat| chat.open_page(&url));
        if manage {
            button(text(tr!("discord.admin.edit")))
                .ghost()
                .small()
                .on_press(move |admin: &mut SpaceAdmin| admin.edit_sound(&edited));
            button(icon(MaterialSymbol::DELETE).extent(Length::px(16.0)))
                .ghost()
                .small()
                .on_press(move |chat: &mut Chat| chat.ask_delete_sound(&id));
        }
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .fill_width()
    .any()
}

fn upload_form(admin: &SpaceAdmin) -> Option<Element> {
    let upload = admin.upload.as_ref()?.clone();
    let sticker = matches!(upload, Upload::Sticker(_) | Upload::EditSticker(_));
    let volume = match &upload {
        Upload::Sound { volume, .. } | Upload::EditSound { volume, .. } => Some(*volume),
        Upload::Sticker(_) | Upload::EditSticker(_) => None,
    };
    let title = match &upload {
        Upload::Sticker(picked) | Upload::Sound { picked, .. } => picked.name.clone(),
        Upload::EditSticker(_) | Upload::EditSound { .. } => tr!("discord.admin.edit").to_string(),
    };
    Some(
        card(
            column! {
                text(title).label().semibold();
                text(tr!("discord.admin.expression-name")).caption().semibold().muted();
                text_field(&admin.docs.upload_name).max_len(LONGEST_NAME).fill_width();
                text(match sticker {
                    true => tr!("discord.admin.sticker-emoji"),
                    false => tr!("discord.admin.sound-emoji"),
                })
                .caption()
                .semibold()
                .muted();
                text_field(&admin.docs.upload_tags).max_len(LONGEST_NAME).width(160.0);
                if sticker {
                    text(tr!("discord.admin.sticker-description")).caption().semibold().muted();
                    text_field(&admin.docs.upload_description).max_len(100).fill_width();
                }
                if let Some(volume) = volume {
                    field(
                        tr!("discord.admin.sound-volume"),
                        slider(volume)
                            .range(0.0..=1.0)
                            .step(0.01)
                            .on_commit(|admin: &mut SpaceAdmin, volume: f32| admin.set_upload_volume(volume))
                            .width(200.0),
                    );
                }
                row! {
                    spacer().grow(1.0);
                    button(text(tr!("discord.manage.cancel")))
                        .ghost()
                        .on_press(|admin: &mut SpaceAdmin| admin.upload.set(None));
                    button(text(tr!("discord.manage.save")))
                        .primary()
                        .enabled(!admin.is_saving())
                        .on_press(|chat: &mut Chat| chat.submit_upload());
                }
                .gap(Space::SNUG)
                .fill_width();
            }
            .gap(Space::SNUG)
            .fill_width(),
        )
        .any(),
    )
}
