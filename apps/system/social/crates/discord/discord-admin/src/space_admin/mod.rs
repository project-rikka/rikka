mod audit;
mod automod;
mod bans;
mod community;
mod expressions;
mod hooks;
mod invites;
mod members;
mod onboarding;
mod overview;
mod roles;
mod safety;
mod widgets;

use discord_hub::account::LinkedAccount;
use discord_hub::chat::Chat;
use discord_hub::desk;
use discord_hub::space_admin::section::Section;
use discord_hub::space_admin::{Load, Opened, SpaceAdmin};
use rikka_app::prelude::*;
use rikka_widgets::column;

pub(crate) use invites::invite_row;

pub(crate) const STAGE: &str = "discord-space-admin";
const PICKS_MOST: f32 = 180.0;

pub(crate) fn loading<T>(load: &Load<T>, shown: impl FnOnce(&T) -> Element) -> Element {
    match load {
        None => motion::swap(
            "loading",
            container(spinner())
                .center()
                .fill_width()
                .padding(Inset::all(Space::LOOSE)),
        ),
        Some(Err(error_message)) => motion::swap(
            "failed",
            text(error_message.clone()).caption().danger().fill_width(),
        ),
        Some(Ok(value)) => motion::swap("loaded", shown(value)),
    }
}

pub(crate) fn toggle<T: PartialEq + Copy>(listed: &mut Vec<T>, item: T, on: bool) {
    listed.retain(|known| *known != item);
    if on {
        listed.push(item);
    }
}

pub(crate) fn picks<T: Copy + PartialEq + 'static>(
    choices: Vec<(T, String)>,
    chosen: &[T],
    set: impl Fn(&mut SpaceAdmin, T, bool) + Clone + 'static,
) -> Element {
    scrollable(
        column_of(choices.into_iter().map(|(id, name)| {
            let set = set.clone();
            checkbox(chosen.contains(&id))
                .label(text(name).label())
                .on_toggle(move |admin: &mut SpaceAdmin, on: bool| set(admin, id, on))
                .any()
        }))
        .gap(Space::HAIR)
        .fill_width(),
    )
    .max_height(PICKS_MOST)
    .fill_width()
    .any()
}

pub(crate) fn hint(label: Label) -> Element {
    text(label).caption().muted().fill_width().any()
}

fn section_item(section: Section) -> NavItem {
    let symbol = match section.is_link() {
        true => MaterialSymbol::OPEN_IN_NEW,
        false => section.symbol(),
    };
    let item = nav_item(section.title()).icon(symbol);
    match section {
        Section::Delete => item.tint(palette().danger),
        _ => item,
    }
}

pub fn view(chat: &Chat) -> Element {
    let admin = chat.space_admin();
    let Some(opened) = admin.opened().cloned() else {
        return spacer().any();
    };
    let Some(linked) = chat.linked(&opened.key) else {
        return spacer().any();
    };
    let Some(space) = linked.space(&opened.space) else {
        return spacer().any();
    };
    let owner = linked.me().is_some_and(|me| space.owned_by(&me.id));
    let sections = Section::available(space, owner);
    let section = admin.section();
    let mut entries: Vec<NavItem> = Vec::new();
    let mut indices: Vec<Option<Section>> = Vec::new();
    let mut group = None;
    for listed in &sections {
        if group != Some(listed.group()) {
            group = Some(listed.group());
            entries.push(nav_header(listed.group().title()));
            indices.push(None);
        }
        entries.push(section_item(*listed));
        indices.push(Some(*listed));
    }
    let at = indices
        .iter()
        .position(|entry| *entry == Some(section))
        .unwrap_or(0);
    let nav = column! {
        container(text(space.name.clone()).label().semibold().no_wrap())
            .padding(Inset::xy(Space::SNUG, Space::TIGHT));
        nav_list(at)
            .items(entries)
            .on_select(move |chat: &mut Chat, index: usize| {
                if let Some(Some(chosen)) = indices.get(index) {
                    chat.show_space_admin(*chosen);
                }
            })
            .grow(1.0);
    }
    .gap(Space::TIGHT)
    .fill();
    let body = column! {
        body(chat, linked, &opened, section).grow(1.0).fill_width();
        if admin.is_dirty() {
            crate::manage::unsaved_bar(
                admin.is_warned(),
                admin.is_saving(),
                |chat: &mut Chat| chat.reset_space_admin(),
                |chat: &mut Chat| chat.save_space_admin(),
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

fn body(chat: &Chat, linked: &LinkedAccount, opened: &Opened, section: Section) -> Element {
    let admin = chat.space_admin();
    let space = &opened.space;
    match section {
        Section::Overview => overview::view(admin, linked, space),
        Section::Roles => roles::view(admin, linked, space),
        Section::Emoji => expressions::emoji(admin, linked, space),
        Section::Stickers => expressions::stickers(admin, linked, space),
        Section::Soundboard => expressions::sounds(admin, linked, space),
        Section::Widget => widgets::widget(admin, linked, space),
        Section::Template => widgets::template(admin),
        Section::Vanity => widgets::vanity(admin, linked, space),
        Section::Integrations => hooks::view(admin, linked, space),
        Section::Safety => safety::view(admin, linked, space),
        Section::AutoMod => automod::view(admin, linked, space),
        Section::Community => community::view(admin, linked, space),
        Section::Onboarding => onboarding::view(admin, linked, space),
        Section::Welcome => community::welcome(admin, linked, space),
        Section::Members => members::view(admin, linked, space),
        Section::Invites => invites::view(admin, linked, space),
        Section::Bans => bans::view(admin),
        Section::AuditLog => audit::view(admin, linked, space),
        Section::Delete => safety::delete(linked, space),
        Section::Boost | Section::Subscriptions | Section::Insights => spacer().any(),
    }
}
