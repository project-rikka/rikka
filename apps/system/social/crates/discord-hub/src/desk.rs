use rikka_app::prelude::*;

use crate::account::{LinkedAccount, Location};
use crate::chat::Chat;

const BODY: &str = "discord-desk";

pub type Body = (&'static str, social_kit::ViewId);

pub fn body() -> Body {
    here_key(BODY)
}

pub fn here_key(name: &'static str) -> Body {
    (name, Chat::here_id())
}

pub(crate) fn place_title(linked: &LinkedAccount, location: &Location) -> String {
    let channel = location
        .channel
        .as_ref()
        .and_then(|channel| linked.channel(channel))
        .map(|channel_info| linked.channel_title(channel_info));
    let space = location
        .scope
        .space()
        .and_then(|space| linked.space(space))
        .map(|space_info| space_info.name.clone());
    match (space, channel) {
        (Some(space), Some(channel)) => format!("{channel} · {space}"),
        (Some(space), None) => space,
        (None, Some(channel)) => channel,
        (None, None) => tr!("discord.title").to_string(),
    }
}
