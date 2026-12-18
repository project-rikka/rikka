mod links;
mod overview;
mod permissions;

use discord_hub::channel_admin::Section;
use discord_hub::chat::Chat;
use discord_hub::desk;
use rikka_app::prelude::*;
use rikka_widgets::column;

pub(crate) const STAGE: &str = "discord-channel-admin";

fn section_item(section: Section) -> NavItem {
    let (symbol, danger) = match section {
        Section::Overview => (MaterialSymbol::INFO, false),
        Section::Permissions => (MaterialSymbol::LOCK, false),
        Section::Invites => (MaterialSymbol::PERSON_ADD, false),
        Section::Integrations => (MaterialSymbol::EXTENSION, false),
        Section::Delete => (MaterialSymbol::DELETE, true),
    };
    let item = nav_item(section.title()).icon(symbol);
    match danger {
        true => item.tint(palette().danger),
        false => item,
    }
}

pub fn view(chat: &Chat) -> Element {
    let admin = chat.channel_admin();
    let Some(opened) = admin.opened.as_ref().cloned() else {
        return spacer().any();
    };
    let Some(linked) = chat.linked(&opened.key) else {
        return spacer().any();
    };
    let Some(channel) = linked.channel(&opened.channel) else {
        return spacer().any();
    };
    let sections = Section::available(channel.kind);
    let section = *admin.section;
    let at = sections
        .iter()
        .position(|known| *known == section)
        .unwrap_or(0);
    let listed = sections.clone();
    let nav = column! {
        container(text(linked.channel_title(channel)).label().semibold().no_wrap())
            .padding(Inset::xy(Space::SNUG, Space::TIGHT));
        nav_list(at)
            .items(sections.iter().map(|section| section_item(*section)))
            .on_select(move |chat: &mut Chat, index: usize| {
                if let Some(chosen) = listed.get(index) {
                    chat.show_channel_admin(*chosen);
                }
            })
            .grow(1.0);
    }
    .gap(Space::TIGHT)
    .fill();
    let body = match section {
        Section::Overview => overview::view(admin, linked),
        Section::Permissions => permissions::view(admin, linked),
        Section::Invites => links::invites(admin, &opened),
        Section::Integrations => links::hooks(admin),
        Section::Delete => links::delete(linked, &opened.channel),
    };
    let body = column! {
        body.grow(1.0).fill_width();
        if admin.is_dirty() {
            crate::manage::unsaved_bar(
                *admin.warned,
                *admin.saving,
                |chat: &mut Chat| chat.reset_channel_admin(),
                |chat: &mut Chat| chat.save_channel_admin(),
            );
        }
    }
    .gap(Space::NORMAL)
    .fill();
    let split = split_view(nav, body)
        .heading(section.title())
        .shows(at)
        .build()
        .keyed(desk::here_key(STAGE));
    let mut layers = vec![split];
    layers.extend(crate::manage::overlays(chat, desk::here_key(STAGE)));
    column_of(layers).fill().any()
}
