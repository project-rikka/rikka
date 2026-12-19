use discord_core::{Channel, MessageId};
use discord_hub::chat::Chat;
use discord_hub::conversation::AREA;
use discord_hub::conversation::overlay::{Listing, Overlay};
use discord_hub::conversation::time;
use rikka_app::prelude::*;
use rikka_ui::Element;
use rikka_widgets::{column, row};

use crate::conversation::header::THREADS;

const WIDTH: f32 = 420.0;
const HEIGHT: f32 = 460.0;
const NAMING: f32 = 380.0;

pub(super) fn view(chat: &Chat) -> Element {
    let overlay = chat.conversation().overlay();
    let archived = overlay.archived();
    let key = chat
        .conversation()
        .shown()
        .map(|(key, _)| key.clone())
        .unwrap_or_default();
    let body = match overlay.threads() {
        Listing::Loading => motion::swap("loading", container(spinner()).center().fill()),
        Listing::Failed(caption) => motion::swap(
            "failed",
            status_page(MaterialSymbol::ERROR, caption.clone())
                .tint(palette().danger)
                .fill(),
        ),
        Listing::Ready(threads) if threads.is_empty() => motion::swap(
            "empty",
            status_page(
                MaterialSymbol::FORUM,
                tr!("discord.conversation.no-threads"),
            )
            .fill(),
        ),
        Listing::Ready(threads) => {
            let rows: Vec<Element> = threads
                .iter()
                .map(|thread| thread_row(&key, thread))
                .collect();
            motion::swap(
                "rows",
                scrollable(column_of(rows).gap(Space::HAIR).fill_width()).fill(),
            )
        }
    };
    popover(
        column! {
            row! {
                text(tr!("discord.conversation.threads")).heading().semibold().grow(1.0);
                button(text(tr!("discord.conversation.create-thread")))
                    .small()
                    .primary()
                    .on_press(|overlay: &mut Overlay| overlay.ask_new_thread(None, ""));
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .fill_width();
            segmented(usize::from(archived))
                .segment(tr!("discord.conversation.active-threads"))
                .segment(tr!("discord.conversation.archived-threads"))
                .on_select(|chat: &mut Chat, picked: usize| chat.pick_thread_list(picked == 1))
                .fill_width();
            body;
        }
        .gap(Space::NORMAL)
        .size(Length::px(WIDTH), Length::px(HEIGHT)),
    )
    .on_dismiss(|overlay: &mut Overlay| overlay.close())
    .build()
    .anchored(Anchor::new(THREADS, AnchorEdge::BelowEnd).offset(0.0, Space::TIGHT.px()))
}

fn thread_row(key: &str, thread: &Channel) -> Element {
    let count = thread.thread.as_ref().map_or(0, |about| about.messages);
    let active = thread.last_activity.map(time::sent_at).unwrap_or_default();
    let to_open = thread.clone();
    let key = key.to_owned();
    container(
        row! {
            icon(MaterialSymbol::FORUM).extent(Length::px(20.0)).color(palette().text_muted);
            column! {
                text(thread.name.clone()).label().semibold().no_wrap().fill_width();
                text(tr!("discord.conversation.thread-summary", count = i64::from(count), at = active.as_str()))
                    .caption()
                    .muted()
                    .no_wrap()
                    .fill_width();
            }
            .gap(Space::HAIR)
            .grow(1.0)
            .min_width(0.0);
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width(),
    )
    .padding(Inset::all(Space::SNUG))
    .radius(Corner::Item)
    .focusless()
    .on_press(move |chat: &mut Chat| chat.open_thread(&key, to_open.clone()))
    .fill_width()
    .any()
}

pub(super) fn naming(chat: &Chat, from: Option<&MessageId>) -> Element {
    let overlay = chat.conversation().overlay();
    let creating = overlay.creating();
    let made = from.cloned();
    let submitted = from.cloned();
    popover(
        column! {
            text(tr!("discord.conversation.new-thread")).heading().semibold();
            text_field(overlay.thread_name())
                .placeholder(tr!("discord.conversation.thread-name"))
                .autofocus(true)
                .on_submit(move |chat: &mut Chat| chat.create_thread(submitted))
                .fill_width();
            row! {
                spacer().grow(1.0);
                button(text(tr!("discord.conversation.cancel")))
                    .ghost()
                    .on_press(|overlay: &mut Overlay| overlay.close());
                button(text(tr!("discord.conversation.create")))
                    .primary()
                    .loading(creating)
                    .on_press(move |chat: &mut Chat| chat.create_thread(made));
            }
            .gap(Space::SNUG)
            .fill_width();
        }
        .gap(Space::NORMAL)
        .width(NAMING),
    )
    .on_dismiss(|overlay: &mut Overlay| overlay.close())
    .build()
    .anchored(Anchor::centered_on(AREA))
}
