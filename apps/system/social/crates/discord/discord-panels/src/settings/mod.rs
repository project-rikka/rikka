mod accounts;
mod alerts;
mod appearance;
mod voice;

use discord_hub::chat::Chat;
use discord_hub::settings::section::Section;
use rikka_app::prelude::*;

pub fn view(chat: &Chat) -> impl View {
    let section = chat.settings().section();
    split_view(nav(section), body(chat, section))
        .heading(section.title())
        .shows(section.index())
}

fn nav(section: Section) -> impl View {
    nav_list(section.index())
        .items(Section::ALL.map(section_item))
        .on_select(|chat: &mut Chat, index: usize| chat.show_settings(Section::from_index(index)))
}

fn section_item(section: Section) -> NavItem {
    nav_item(section.title()).icon(section.symbol())
}

fn body(chat: &Chat, section: Section) -> Element {
    match section {
        Section::Accounts => accounts::view(chat),
        Section::Voice => component(|chat: &Chat| chat, voice::view).any(),
        Section::Notifications => alerts::view(chat),
        Section::Appearance => appearance::view(chat),
    }
}
