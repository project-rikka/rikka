use std::sync::Arc;

use bilibili_api::{ChatMessage, Conversation, Mid, Said};
use rikka_app::prelude::*;
use rikka_widgets::{column, row};
use social_surface::{Plain, Translations};

use crate::hub::Bili;
use crate::nav::Route;
use crate::{brand, pictures, translation, wording};

const LIST: f32 = 320.0;
const FACE: f32 = 40.0;
const BUBBLE: f32 = 480.0;
const PICTURE: f32 = 240.0;
const MOST_MESSAGE: usize = 500;

pub(crate) fn view(bili: &Bili, talker: Option<Mid>) -> Element {
    let wide = bili.here().is_wide();
    let conversations: Arc<[Conversation]> = bili
        .here_linked()
        .map(|linked| Arc::clone(&linked.conversations))
        .unwrap_or_else(|| Arc::from([]));
    let list = conversation_list(bili, &conversations, talker);
    let body = match (talker, wide) {
        (Some(talker), true) => row! {
            container(list).width(LIST).fill_height();
            rule_upright();
            chat(bili, talker).grow(1.0).fill_height();
        }
        .fill()
        .any(),
        (Some(talker), false) => chat(bili, talker),
        (None, _) => list,
    };
    let title = talker
        .and_then(|talker| {
            conversations
                .iter()
                .find(|conversation| conversation.talker == talker)
        })
        .and_then(|conversation| conversation.name.clone())
        .unwrap_or_else(|| tr!("bilibili.nav.messages").to_string());
    super::framed(bili, title, None, None, body)
}

fn conversation_list(
    bili: &Bili,
    conversations: &Arc<[Conversation]>,
    talker: Option<Mid>,
) -> Element {
    if conversations.is_empty() {
        return status_page(MaterialSymbol::CHAT, tr!("bilibili.messages.empty"))
            .fill()
            .any();
    }
    let listed = Arc::clone(conversations);
    let selected = talker.and_then(|talker| {
        listed
            .iter()
            .position(|conversation| conversation.talker == talker)
    });
    let picked = Arc::clone(conversations);
    lazy_column(listed.len(), move |slot| {
        conversation_row(&listed[slot.index])
    })
    .estimate(FACE + 16.0)
    .selected(selected)
    .on_select(move |bili: &mut Bili, index: usize| {
        if let Some(conversation) = picked.get(index) {
            let route = Route::Chat(conversation.talker);
            match bili.here().nav.top() {
                Route::Chat(_) => bili.retab(route),
                _ => bili.go(route),
            }
        }
    })
    .place(&bili.here().side_place)
    .shows("bilibili-conversations")
    .fill()
    .any()
}

fn conversation_row(conversation: &Conversation) -> Element {
    let name = conversation
        .name
        .clone()
        .unwrap_or_else(|| conversation.talker.to_string());
    let preview = conversation
        .last
        .as_ref()
        .map(|last| preview(&last.said))
        .unwrap_or_default();
    row! {
        pictures::face(conversation.face.as_deref().unwrap_or_default(), &name, FACE);
        column! {
            row! {
                text(name.clone()).label().semibold().no_wrap().grow(1.0).min_width(0.0);
                text(wording::since(conversation.at / 1000)).caption().muted().no_wrap();
            }
            .gap(Space::TIGHT)
            .align_items(Align::Center);
            row! {
                text(preview).caption().muted().no_wrap().grow(1.0).min_width(0.0);
                if conversation.unread > 0 {
                    count_badge(conversation.unread).tint(brand::accent());
                }
            }
            .gap(Space::TIGHT)
            .align_items(Align::Center);
        }
        .gap(Space::HAIR)
        .grow(1.0)
        .min_width(0.0);
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .padding(Inset::xy(Space::NORMAL, Space::SNUG))
    .fill_width()
    .any()
}

pub(crate) fn preview(said: &Said) -> String {
    match said {
        Said::Picture { .. } => tr!("bilibili.messages.picture").to_string(),
        Said::Withdrawn => tr!("bilibili.messages.withdrawn").to_string(),
        Said::Unsupported(_) => tr!("bilibili.messages.unsupported").to_string(),
        said => said.preview(),
    }
}

fn chat(bili: &Bili, talker: Mid) -> Element {
    let me = bili.me_id();
    let chat = bili.here().feeds.chat(talker);
    let messages: Vec<ChatMessage> = chat.map(|chat| chat.messages.clone()).unwrap_or_default();
    let older = chat.is_some_and(|chat| chat.older.is_some());
    let loading = chat.is_none_or(|chat| chat.loading);
    let error = chat.and_then(|chat| chat.error.clone());
    let head = usize::from(older || loading);
    let count = messages.len() + head;
    let translations = bili.translations.clone();
    let list = lazy_column(count, move |slot| {
        if slot.index < head {
            return match loading {
                true => super::loading(),
                false => container(
                    button(text(tr!("bilibili.messages.older")))
                        .ghost()
                        .small()
                        .on_press(move |bili: &mut Bili| bili.older_chat(talker)),
                )
                .center()
                .fill_width()
                .any(),
            };
        }
        bubble(&translations, talker, &messages[slot.index - head], me)
    })
    .estimate(48.0)
    .gap(Space::SNUG)
    .padding(Inset::all(Space::LOOSE))
    .follow(true)
    .shows(("bilibili-chat", talker.get()))
    .fill();
    column! {
        error.map(|error| text(error).caption().danger().align(TextAlign::Center).fill_width());
        list.grow(1.0).fill_width();
        row! {
            text_field(&bili.here().chat_draft)
                .placeholder(tr!("bilibili.messages.placeholder"))
                .max_len(MOST_MESSAGE)
                .on_submit(move |bili: &mut Bili| bili.send_message(talker))
                .grow(1.0);
            button(text(tr!("bilibili.messages.send")))
                .primary()
                .on_press(move |bili: &mut Bili| bili.send_message(talker));
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .padding(Inset::all(Space::NORMAL))
        .fill_width();
    }
    .fill()
    .any()
}

fn bubble(
    translations: &Translations,
    talker: Mid,
    message: &ChatMessage,
    me: Option<Mid>,
) -> Element {
    let mine = me == Some(message.sender);
    let foreground = if mine { Color::WHITE } else { palette().text };
    let mut translating = None;
    let content: Element = match &message.said {
        Said::Text(said) => {
            let item = translation::message_item(talker.get(), message.key);
            let Plain {
                text: words,
                note,
                menu,
            } = translations.plain(&item, said, foreground);
            translating = menu;
            column! {
                text(words).label().color(foreground);
                note;
            }
            .gap(Space::HAIR)
            .any()
        }
        Said::Picture { url, width, height } => pictures::natural(url, PICTURE, (*width, *height)),
        Said::Card {
            title,
            summary,
            cover,
            url,
        } => {
            let url = url.clone();
            container(
                column! {
                    cover.as_ref().map(|cover| pictures::framed(cover, PICTURE, PICTURE * 9.0 / 16.0, 6.0));
                    text(title.clone()).label().semibold();
                    if !summary.is_empty() {
                        text(summary.clone()).caption().muted();
                    }
                }
                .gap(Space::TIGHT),
            )
            .on_press(move |bili: &mut Bili| {
                if let Some(url) = url.clone() {
                    bili.follow_url(url);
                }
            })
            .any()
        }
        Said::Tip(tip) => {
            return container(text(tip.clone()).caption().muted())
                .center()
                .fill_width()
                .any();
        }
        Said::Withdrawn => text(tr!("bilibili.messages.withdrawn"))
            .caption()
            .muted()
            .any(),
        Said::Unsupported(_) => text(tr!("bilibili.messages.unsupported"))
            .caption()
            .muted()
            .any(),
    };
    let shell = container(content)
        .padding(Inset::xy(Space::NORMAL, Space::SNUG))
        .radius(Corner::Panel)
        .background(if mine {
            brand::accent()
        } else {
            palette().surface
        })
        .max_width(Length::px(BUBBLE));
    let shell = match translating {
        Some(item) => context_area(shell, move || vec![item.clone()]).any(),
        None => shell.any(),
    };
    container(
        column! {
            shell;
            text(wording::since(message.sent)).caption().muted().no_wrap();
        }
        .gap(Space::HAIR)
        .align_items(if mine { Align::End } else { Align::Start }),
    )
    .align_x(if mine { Align::End } else { Align::Start })
    .fill_width()
    .any()
}
