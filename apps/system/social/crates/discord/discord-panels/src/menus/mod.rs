mod channel;
mod notify;
mod space;

use discord_hub::chat::Chat;
use discord_hub::menus::{Menus, Subject};
use rikka_app::prelude::*;

pub fn view(chat: &Chat) -> Option<Element> {
    let shown = chat.menus().shown()?.clone();
    let linked = chat.linked(&shown.key)?;
    let items = match &shown.subject {
        Subject::Space(space) => space::items(linked, space),
        Subject::Folder(folder) => space::folder_items(linked, folder),
        Subject::Channel(channel) => channel::items(chat, linked, channel),
    };
    Some(
        menu()
            .items(items)
            .on_activate(|menus: &mut Menus, _: usize| menus.close())
            .on_dismiss(|menus: &mut Menus| menus.close())
            .build()
            .keyed(("discord-context-menu", shown.subject.clone()))
            .anchored(shown.anchor),
    )
}
