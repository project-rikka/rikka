use discord_core::Ban;
use discord_hub::chat::Chat;
use discord_hub::space_admin::SpaceAdmin;
use discord_parts::pictures;
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::space_admin::{hint, loading};

pub(super) fn view(admin: &SpaceAdmin) -> Element {
    let filter = admin.ban_filter.to_lowercase();
    loading(&admin.bans, |bans| {
        let shown: Vec<&Ban> = bans
            .iter()
            .filter(|ban| {
                filter.is_empty()
                    || ban.user.handle.to_lowercase().contains(&filter)
                    || ban.user.name().to_lowercase().contains(&filter)
                    || ban.user.id.to_string() == filter
            })
            .collect();
        column! {
            hint(tr!("discord.admin.bans-hint", count = bans.len() as i64));
            search_field(&admin.docs.ban_filter)
                .placeholder(tr!("discord.admin.search-bans"))
                .on_change(|admin: &mut SpaceAdmin| {
                    let filter = admin.docs.ban_filter.text().trim().to_owned();
                    admin.ban_filter.set(filter);
                })
                .fill_width();
            column_of(shown.into_iter().map(ban_row)).gap(Space::TIGHT).fill_width();
        }
        .gap(Space::NORMAL)
        .fill_width()
        .any()
    })
}

fn ban_row(ban: &Ban) -> Element {
    let user = ban.user.id;
    let name = ban.user.name().to_owned();
    card(
        row! {
            pictures::face(ban.user.avatar.as_ref(), &name, 32.0);
            column! {
                text(name.clone()).label().semibold().no_wrap();
                text(ban.reason.clone().unwrap_or_else(|| tr!("discord.admin.no-reason").to_string()))
                    .caption()
                    .muted()
                    .fill_width();
            }
            .gap(Space::HAIR)
            .grow(1.0)
            .min_width(0.0);
            button(text(tr!("discord.admin.revoke-ban")))
                .secondary()
                .small()
                .on_press(move |chat: &mut Chat| chat.ask_unban(&user, &name));
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width(),
    )
    .any()
}
