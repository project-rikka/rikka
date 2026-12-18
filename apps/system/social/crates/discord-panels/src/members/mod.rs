pub mod roster;

use discord_core::{ChannelId, ChannelKind};
use discord_hub::chat::Chat;
use discord_hub::members::WIDTH;
use rikka_app::prelude::*;

use crate::profile;

pub fn view(chat: &Chat, channel: &ChannelId) -> Element {
    let Some(linked) = chat.current() else {
        return spacer().any();
    };
    let Some(channel_info) = linked.channel(channel) else {
        return spacer().any();
    };
    let body = match (channel_info.kind, channel_info.recipients.first()) {
        (ChannelKind::Direct, Some(peer)) => motion::swap(
            ("profile", *peer),
            profile::panel(chat, linked.key(), peer, WIDTH).unwrap_or_else(|| spacer().any()),
        ),
        (ChannelKind::Group, _) => motion::swap(
            "recipients",
            roster::recipients(linked, channel_info, chat.members_place()),
        ),
        _ => roster::view(linked, channel_info, chat.members_place()),
    };
    container(body)
        .background(palette().surface)
        .width(WIDTH)
        .fill_height()
        .any()
}
