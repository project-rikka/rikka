use std::sync::Arc;

use discord_core::Message;
use discord_hub::chat::Chat;
use discord_hub::conversation::overlay::{Listing, Overlay};
use discord_hub::conversation::time;
use discord_parts::pictures;
use rikka_app::prelude::*;
use rikka_ui::Element;
use rikka_widgets::{column, row};

use crate::conversation::header::PINS;

const WIDTH: f32 = 420.0;
const HEIGHT: f32 = 480.0;
const EXCERPT: usize = 280;

pub(super) fn view(chat: &Chat) -> Element {
    let overlay = chat.conversation().overlay();
    let space = chat.conversation().shown().and_then(|(key, channel)| {
        chat.linked(key)
            .and_then(|linked| linked.channel(channel))
            .and_then(|channel_info| channel_info.space)
    });
    let body = match overlay.pins() {
        Listing::Loading => motion::swap("loading", container(spinner()).center().fill()),
        Listing::Failed(caption) => motion::swap(
            "failed",
            status_page(MaterialSymbol::ERROR, caption.clone())
                .tint(palette().danger)
                .fill(),
        ),
        Listing::Ready(pinned) if pinned.is_empty() => motion::swap(
            "empty",
            status_page(
                MaterialSymbol::PUSH_PIN,
                tr!("discord.conversation.no-pins"),
            )
            .fill(),
        ),
        Listing::Ready(pinned) => {
            let rows: Vec<Element> = pinned
                .iter()
                .map(|message| row_of_pin(chat, space.as_ref(), message))
                .collect();
            motion::swap(
                "rows",
                scrollable(column_of(rows).gap(Space::SNUG).fill_width()).fill(),
            )
        }
    };
    popover(
        column! {
            text(tr!("discord.conversation.pinned")).heading().semibold();
            body;
        }
        .gap(Space::NORMAL)
        .size(Length::px(WIDTH), Length::px(HEIGHT)),
    )
    .on_dismiss(|overlay: &mut Overlay| overlay.close())
    .build()
    .anchored(Anchor::new(PINS, AnchorEdge::BelowEnd).offset(0.0, Space::TIGHT.px()))
}

fn row_of_pin(
    chat: &Chat,
    space: Option<&discord_core::SpaceId>,
    message: &Arc<Message>,
) -> Element {
    let name = chat
        .current()
        .map(|linked| linked.display_name(space, &message.author))
        .unwrap_or_else(|| message.author.name().to_owned());
    let excerpt: String = message.content.plain_text().chars().take(EXCERPT).collect();
    let id = message.id;
    container(
        row! {
            pictures::face(message.author.avatar.as_ref(), &name, 32.0);
            column! {
                row! {
                    text(name.clone()).label().semibold().no_wrap().min_width(0.0);
                    text(time::sent_at(message.at)).caption().muted().no_wrap();
                    spacer().grow(1.0);
                    button(text(tr!("discord.conversation.jump")).caption())
                        .small()
                        .secondary()
                        .on_press(move |chat: &mut Chat| chat.jump_from_overlay(&id));
                }
                .gap(Space::SNUG)
                .align_items(Align::Center);
                text(excerpt).body().fill_width();
            }
            .gap(Space::HAIR)
            .grow(1.0)
            .min_width(0.0);
        }
        .gap(Space::SNUG)
        .align_items(Align::Start)
        .fill_width(),
    )
    .padding(Inset::all(Space::SNUG))
    .background(palette().surface_variant.with_alpha(0.5))
    .radius(Corner::Item)
    .fill_width()
    .any()
}
