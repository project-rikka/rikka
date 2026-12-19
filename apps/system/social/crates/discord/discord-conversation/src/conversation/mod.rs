pub mod composer;
pub mod emoji;
pub mod forum;
pub mod header;
pub mod lightbox;
pub mod list;
mod media;
pub mod message;
pub mod overlay;
pub(crate) mod time;

use discord_core::ChannelKind;
use discord_hub::account::{LinkedAccount, Scope};
use discord_hub::chat::Chat;
use discord_hub::conversation::AREA;
use rikka_app::prelude::*;
use rikka_widgets::column;

pub fn view(chat: &Chat) -> Element {
    let Some(linked) = chat.current() else {
        return spacer().fill().any();
    };
    let location = chat.location();
    let Some(channel) = location.channel else {
        return empty(linked, &location.scope);
    };
    let Some(channel_info) = linked.channel(&channel) else {
        return empty(linked, &location.scope);
    };
    let body = match channel_info.kind {
        ChannelKind::Forum => component_with(|chat: &Chat| chat, channel, forum::view)
            .grow(1.0)
            .fill_width()
            .any(),
        kind if kind.holds_messages() => column! {
            component_with(|chat: &Chat| chat, channel, list::view).grow(1.0);
            component_with(|chat: &Chat| chat, channel, composer::view);
        }
        .grow(1.0)
        .fill_width()
        .any(),
        _ => return empty(linked, &location.scope),
    };
    let body = column_of([body.transition(fade())])
        .grow(1.0)
        .fill_width()
        .build()
        .keyed((AREA, channel));
    column_of([
        column! {
            component_with(|chat: &Chat| chat, channel, header::view);
            body;
        }
        .fill()
        .build()
        .keyed(AREA),
        component(|chat: &Chat| chat, overlay::view),
    ])
    .fill()
    .any()
}

fn empty(linked: &LinkedAccount, scope: &Scope) -> Element {
    let (symbol, caption) = match scope {
        Scope::Home => (MaterialSymbol::GROUP, tr!("discord.conversation.home")),
        Scope::Space(space) => (
            MaterialSymbol::TAG,
            match linked.space(space) {
                Some(space_info) => tr!(
                    "discord.conversation.no-channel",
                    name = space_info.name.as_str()
                ),
                None => tr!("discord.conversation.unknown-space"),
            },
        ),
    };
    status_page(symbol, caption).fill().any()
}
