use std::rc::Rc;
use std::sync::Arc;

use jiff::Timestamp;
use rikka_app::prelude::*;
use rikka_ui::hash_of;
use rikka_widgets::{column, row};
use social_surface::{Plain, Translations};
use social_translate::Item;
use twitter_chat::{Attachment, Body, Contents, MediaAttachment, MediaType, Message};
use twitter_client::{ChatConversation, ChatSnapshot};
use twitter_core::{User, UserId};

use crate::app::surface::SERVICE;
use crate::app::{Breadth, Twitter};
use crate::chats::{Chats, Phase};
use crate::posts::{FACE, badge};
use crate::{brand, format, pictures};

const INBOX: f32 = 340.0;
const BAR: f32 = 53.0;
const ROW: f32 = 76.0;
const BUBBLE: f32 = 380.0;
const PHOTO: f32 = 260.0;
const HEADER_FACE: f32 = 32.0;
const PROFILE_FACE: f32 = 64.0;
const PREVIEW: usize = 80;
const PASSCODE_WIDTH: f32 = 340.0;
const REACTIONS: [&str; 6] = ["❤️", "😂", "😮", "😢", "👍", "👎"];
const ESTIMATE: f32 = 56.0;
const LEAD: u64 = u64::MAX;
const FINDER_WIDTH: f32 = 520.0;
const FINDER_LIST: f32 = 420.0;

pub(crate) fn view(twitter: &Twitter) -> Element {
    let chats = twitter.chats();
    match twitter.mail_phase() {
        Phase::Idle | Phase::Checking | Phase::Loading => {
            motion::swap("loading", container(spinner()).center().fill())
        }
        Phase::Passcode | Phase::Unlocking => motion::swap(
            "passcode",
            passcode(chats, twitter.mail_phase() == Phase::Unlocking),
        ),
        Phase::Unavailable => motion::swap(
            "unavailable",
            status_page(MaterialSymbol::LOCK, tr!("twitter.chats.unavailable"))
                .action(
                    button(text(tr!("twitter.chats.set-up")))
                        .secondary()
                        .on_press(|twitter: &mut Twitter| {
                            twitter.follow_url("https://x.com/i/chat".to_owned())
                        }),
                )
                .fill(),
        ),
        Phase::Failed(error) => motion::swap(
            "failed",
            status_page(MaterialSymbol::ERROR, error.clone())
                .tint(palette().danger)
                .action(
                    button(text(tr!("twitter.retry")))
                        .secondary()
                        .on_press(Twitter::retry_chats),
                )
                .fill(),
        ),
        Phase::Ready => motion::swap("ready", ready(twitter)),
    }
}

fn passcode(chats: &Chats, unlocking: bool) -> Element {
    let card = column! {
        icon(MaterialSymbol::LOCK).extent(Length::px(40.0)).color(brand::accent());
        text(tr!("twitter.chats.passcode-title")).title().bold().align(TextAlign::Center).fill_width();
        text(tr!("twitter.chats.passcode-detail")).label().muted().align(TextAlign::Center).fill_width();
        text_field(chats.passcode())
            .placeholder(tr!("twitter.chats.passcode"))
            .secret(true)
            .autofocus(true)
            .on_submit(Twitter::unlock_chats)
            .fill_width();
        collapsible(chats.passcode_error().map(|error| text(error.to_owned()).caption().danger().fill_width()))
            .fill_width();
        button(text(tr!("twitter.chats.unlock")).label().bold())
            .primary()
            .loading(unlocking)
            .on_press(Twitter::unlock_chats)
            .fill_width();
    }
    .gap(Space::NORMAL)
    .align_items(Align::Center)
    .width(PASSCODE_WIDTH);
    container(card).center().fill().any()
}

fn ready(twitter: &Twitter) -> Element {
    if twitter.is_thread() {
        return component(|twitter: &Twitter| twitter, conversation_pane)
            .fill()
            .any();
    }
    let narrow = twitter.breadth() == Breadth::Narrow;
    if narrow {
        let open = twitter.opened_chat().is_some();
        page_stack(
            usize::from(open),
            match open {
                true => component(|twitter: &Twitter| twitter, conversation_pane)
                    .fill()
                    .any(),
                false => component(|twitter: &Twitter| twitter, inbox).fill().any(),
            },
        )
        .fill()
        .any()
    } else {
        row! {
            component(|twitter: &Twitter| twitter, inbox).width(INBOX).fill_height();
            container(spacer()).width(1.0).fill_height().background(palette().outline);
            component(|twitter: &Twitter| twitter, conversation_pane).grow(1.0).fill_height();
        }
        .fill()
        .any()
    }
}

pub(crate) fn others(
    snapshot: &ChatSnapshot,
    conversation: &ChatConversation,
    me: Option<UserId>,
) -> Vec<Arc<User>> {
    conversation
        .members
        .iter()
        .filter(|member| Some(**member) != me)
        .filter_map(|member| snapshot.users.get(member).cloned())
        .collect()
}

pub(crate) fn title(
    snapshot: &ChatSnapshot,
    conversation: &ChatConversation,
    me: Option<UserId>,
) -> String {
    if let Some(name) = conversation
        .group
        .as_ref()
        .and_then(|group| group.name.clone())
    {
        return name;
    }
    let names: Vec<String> = others(snapshot, conversation, me)
        .iter()
        .map(|user| user.name.clone())
        .collect();
    match names.is_empty() {
        true => tr!("twitter.chats.unknown").to_string(),
        false => names.join(", "),
    }
}

fn conversation_face(
    snapshot: &ChatSnapshot,
    conversation: &ChatConversation,
    me: Option<UserId>,
    side: f32,
) -> Element {
    let others = others(snapshot, conversation, me);
    match (conversation.group.is_some(), others.first()) {
        (false, Some(user)) => pictures::face(user, side).any(),
        _ => container(
            icon(MaterialSymbol::GROUP)
                .extent(Length::px(side * 0.55))
                .color(palette().text_muted),
        )
        .center()
        .size(Length::px(side), Length::px(side))
        .background(palette().surface_variant)
        .radius(side / 2.0)
        .any(),
    }
}

fn timestamp(message: &Message) -> Option<Timestamp> {
    message
        .sent_at_ms
        .and_then(|millis| Timestamp::from_millisecond(millis).ok())
}

pub(crate) fn summary(message: &Message, mine: bool) -> String {
    let body = match &message.body {
        Body::Contents(contents) if !contents.text.is_empty() => {
            rikka_format::truncate(&contents.text, PREVIEW).into_owned()
        }
        Body::Contents(contents) => match contents.attachments.first() {
            Some(Attachment::Media(media)) => attachment_label(media.kind).to_string(),
            Some(Attachment::Post { .. }) => tr!("twitter.chats.shared-post").to_string(),
            Some(Attachment::Link { url, .. }) => url.clone(),
            _ => String::new(),
        },
        Body::Locked | Body::Unreadable => tr!("twitter.chats.encrypted").to_string(),
        Body::Deleted => tr!("twitter.chats.deleted").to_string(),
    };
    match mine {
        true => tr!("twitter.chats.you", text = body.as_str()).to_string(),
        false => body,
    }
}

fn attachment_label(kind: MediaType) -> Label {
    match kind {
        MediaType::Image => tr!("twitter.chats.photo"),
        MediaType::Gif => tr!("twitter.chats.gif"),
        MediaType::Video => tr!("twitter.chats.video"),
        MediaType::Audio => tr!("twitter.chats.audio"),
        MediaType::File => tr!("twitter.chats.file"),
    }
}

fn inbox(twitter: &Twitter) -> Element {
    let chats = twitter.chats();
    let snapshot = twitter.mail_snapshot();
    let me = twitter.me().map(|me| me.id);
    let selected = chats.open_id().and_then(|open| {
        snapshot
            .conversations
            .iter()
            .position(|conversation| conversation.id == open)
    });
    let header = row! {
        text(tr!("twitter.chats.title")).title().bold().no_wrap().grow(1.0);
        button(icon(MaterialSymbol::EDIT_SQUARE).extent(Length::px(20.0)))
            .ghost()
            .icon_only()
            .on_press(Twitter::open_finder)
            .tooltip(tr!("twitter.chats.new"));
    }
    .align_items(Align::Center)
    .padding(Inset::xy(Space::NORMAL, Space::TIGHT))
    .height(BAR)
    .fill_width();
    if snapshot.conversations.is_empty() {
        return column! {
            header;
            status_page(MaterialSymbol::MAIL, tr!("twitter.chats.empty"))
                .action(button(text(tr!("twitter.chats.new"))).primary().on_press(Twitter::open_finder))
                .fill();
        }
        .fill()
        .any();
    }
    let count = snapshot.conversations.len();
    let names: Rc<[u64]> = snapshot
        .conversations
        .iter()
        .map(|conversation| hash_of(&conversation.id))
        .collect();
    let rows = Arc::clone(&snapshot);
    let list = lazy_column(count, move |slot| {
        conversation_row(&rows, &rows.conversations[slot.index], me)
    })
    .uniform(Length::px(ROW))
    .place(chats.inbox_place())
    .shows(twitter.current_key())
    .selected(selected)
    .lit(true)
    .named(move |index| names.get(index).copied().unwrap_or_default())
    .on_select(move |twitter: &mut Twitter, index: usize| {
        let id = twitter
            .mail_snapshot()
            .conversations
            .get(index)
            .map(|conversation| conversation.id.clone());
        if let Some(id) = id {
            twitter.open_chat(id);
        }
    })
    .on_approach_end(|twitter: &mut Twitter| twitter.more_chats())
    .fill_width()
    .grow(1.0);
    column! {
        header;
        list;
    }
    .fill()
    .any()
}

fn conversation_row(
    snapshot: &ChatSnapshot,
    conversation: &ChatConversation,
    me: Option<UserId>,
) -> Element {
    let last = conversation.thread.last();
    let mine = last.is_some_and(|message| {
        Some(message.sender.as_str()) == me.map(|me| me.to_string()).as_deref()
    });
    let unread = conversation.unread > 0;
    let handle = match conversation.group {
        Some(_) => None,
        None => others(snapshot, conversation, me)
            .first()
            .map(|user| format!("@{}", user.handle)),
    };
    let when = last.and_then(timestamp).map(format::since);
    let preview = last
        .map(|message| summary(message, mine))
        .unwrap_or_default();
    let mut name_line = text(title(snapshot, conversation, me))
        .label()
        .no_wrap()
        .shrink(1.0);
    if unread {
        name_line = name_line.bold();
    }
    let mut preview_line = text(preview).label().no_wrap().fill_width();
    preview_line = match unread {
        true => preview_line.bold(),
        false => preview_line.muted(),
    };
    row! {
        conversation_face(snapshot, conversation, me, FACE);
        column! {
            row! {
                name_line;
                handle.map(|handle| text(handle).label().muted().no_wrap().shrink(1.0));
                when.map(|when| text(format!("· {when}")).label().muted().no_wrap());
                spacer().grow(1.0);
                conversation.muted.then(|| icon(MaterialSymbol::NOTIFICATIONS_OFF).extent(Length::px(16.0)).color(palette().text_muted));
            }
            .gap(Space::TIGHT)
            .align_items(Align::Center)
            .fill_width();
            preview_line;
        }
        .gap(Space::HAIR)
        .grow(1.0);
        unread.then(|| container(spacer()).size(Length::px(10.0), Length::px(10.0)).radius(5.0).background(brand::accent()));
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .padding(Inset::xy(Space::NORMAL, Space::SNUG))
    .height(ROW)
    .fill_width()
    .any()
}

fn conversation_pane(twitter: &Twitter) -> Element {
    let Some(conversation) = twitter.opened_chat() else {
        return motion::swap(
            "none",
            container(
                column! {
                    text(tr!("twitter.chats.select-title")).title().bold();
                    text(tr!("twitter.chats.select-detail")).label().muted();
                    button(text(tr!("twitter.chats.new"))).primary().on_press(Twitter::open_finder);
                }
                .gap(Space::SNUG)
                .align_items(Align::Start)
                .padding(Inset::all(Space::WIDE)),
            )
            .center()
            .fill(),
        );
    };
    let snapshot = twitter.mail_snapshot();
    let me = twitter.me().map(|me| me.id);
    let narrow = twitter.breadth() == Breadth::Narrow;
    let others = others(&snapshot, &conversation, me);
    let subtitle = match (&conversation.group, others.first()) {
        (None, Some(user)) => Some(format!("@{}", user.handle)),
        (Some(_), _) => Some(
            tr!(
                "twitter.chats.members",
                count = conversation.members.len() as i64
            )
            .to_string(),
        ),
        _ => None,
    };
    let profile = match (&conversation.group, others.first()) {
        (None, Some(user)) => Some(user.handle.clone()),
        _ => None,
    };
    let header = row! {
        narrow.then(|| {
            button(icon(MaterialSymbol::ARROW_BACK).extent(Length::px(20.0)))
                .ghost()
                .icon_only()
                .on_press(Twitter::close_chat)
                .tooltip(tr!("twitter.back"))
        });
        conversation_face(&snapshot, &conversation, me, HEADER_FACE);
        column! {
            text(title(&snapshot, &conversation, me)).label().bold().no_wrap();
            subtitle.map(|subtitle| text(subtitle).caption().muted().no_wrap());
        }
        .grow(1.0);
        profile.map(|handle| {
            button(icon(MaterialSymbol::INFO).extent(Length::px(20.0)))
                .ghost()
                .icon_only()
                .on_press(move |twitter: &mut Twitter| twitter.open_profile(handle.clone()))
                .tooltip(tr!("twitter.chats.profile"))
        });
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .padding(Inset::xy(Space::NORMAL, Space::TIGHT))
    .height(BAR)
    .fill_width();
    column! {
        header;
        rule();
        messages(twitter, &snapshot, &conversation, me, others.first().cloned()).grow(1.0).fill_width();
        composer(twitter);
    }
    .fill()
    .any()
}

#[derive(Clone)]
enum Cell {
    Lead,
    Message(usize),
}

fn messages(
    twitter: &Twitter,
    snapshot: &Arc<ChatSnapshot>,
    conversation: &Arc<ChatConversation>,
    me: Option<UserId>,
    partner: Option<Arc<User>>,
) -> Element {
    let me_text = me.map(|me| me.to_string()).unwrap_or_default();
    let listed: Vec<usize> = conversation
        .thread
        .messages()
        .iter()
        .enumerate()
        .filter(|(_, message)| !matches!(message.body, Body::Deleted))
        .map(|(index, _)| index)
        .collect();
    let mut cells = vec![Cell::Lead];
    cells.extend(listed.iter().copied().map(Cell::Message));
    let names: Rc<[u64]> = cells
        .iter()
        .map(|cell| match cell {
            Cell::Lead => LEAD,
            Cell::Message(index) => hash_of(&conversation.thread.messages()[*index].sequence),
        })
        .collect();
    let seen_mine = conversation
        .members
        .iter()
        .filter(|member| Some(**member) != me)
        .filter_map(|member| conversation.thread.read_until(&member.to_string()))
        .max_by(|left, right| twitter_chat::compare_sequences(left, right))
        .map(str::to_owned);
    let last_mine = conversation
        .thread
        .messages()
        .iter()
        .rev()
        .find(|message| message.sender == me_text && !matches!(message.body, Body::Deleted))
        .map(|message| message.sequence.clone());
    let loading = twitter.chats().is_loading_history();
    let has_more = conversation.has_more;
    let group = conversation.group.is_some();
    let cells: Rc<[Cell]> = cells.into();
    let count = cells.len();
    let snapshot = Arc::clone(snapshot);
    let conversation = Arc::clone(conversation);
    let id = conversation.id.clone();
    let translations = twitter.translations.clone();
    let list = lazy_column(count, move |slot| match &cells[slot.index] {
        Cell::Lead => lead(
            &snapshot,
            &conversation,
            partner.as_ref(),
            loading,
            has_more,
            me,
        ),
        Cell::Message(index) => {
            let messages = conversation.thread.messages();
            let message = &messages[*index];
            let previous = index.checked_sub(1).and_then(|at| messages.get(at));
            let joined = previous.is_some_and(|previous| {
                previous.sender == message.sender && !matches!(previous.body, Body::Deleted)
            });
            let mine = message.sender == me_text;
            let status =
                (mine && last_mine.as_deref() == Some(message.sequence.as_str())).then(|| {
                    let seen = seen_mine.as_deref().is_some_and(|seen| {
                        twitter_chat::compare_sequences(seen, &message.sequence).is_ge()
                    });
                    match seen {
                        true => tr!("twitter.chats.seen"),
                        false => tr!("twitter.chats.sent"),
                    }
                });
            bubble_row(
                &snapshot,
                &conversation,
                message,
                &translations,
                Bubble {
                    mine,
                    joined,
                    group,
                    status,
                },
            )
        }
    })
    .estimate(ESTIMATE)
    .follow(true)
    .gravity(Gravity::End)
    .place(twitter.chats().messages_place())
    .shows(hash_of(&id))
    .named(move |index| names.get(index).copied().unwrap_or_default())
    .padding(Inset::xy(Space::NORMAL, Space::SNUG))
    .on_approach_start(|twitter: &mut Twitter| twitter.older_chat())
    .fill_width()
    .grow(1.0);
    list.any()
}

fn lead(
    snapshot: &ChatSnapshot,
    conversation: &ChatConversation,
    partner: Option<&Arc<User>>,
    loading: bool,
    has_more: bool,
    me: Option<UserId>,
) -> Element {
    if loading || has_more {
        return container(spinner())
            .center()
            .height(64.0)
            .fill_width()
            .any();
    }
    let profile = match (&conversation.group, partner) {
        (None, Some(user)) => {
            let handle = user.handle.clone();
            Some(
                container(
                    column! {
                        pictures::face(user, PROFILE_FACE);
                        row! {
                            text(user.name.clone()).label().bold().no_wrap();
                            badge(user, 16.0);
                        }
                        .gap(Space::TIGHT)
                        .align_items(Align::Center);
                        text(format!("@{}", user.handle)).caption().muted();
                        user.counts.followers.map(|followers| {
                            text(tr!("twitter.chats.followers", followers = format::count(followers).as_str())).caption().muted()
                        });
                    }
                    .gap(Space::TIGHT)
                    .align_items(Align::Center),
                )
                .on_press(move |twitter: &mut Twitter| twitter.open_profile(handle.clone()))
                .padding(Inset::all(Space::NORMAL))
                .radius(Corner::Panel)
                .any(),
            )
        }
        _ => None,
    };
    column! {
        profile;
        if conversation.group.is_some() {
            conversation_face(snapshot, conversation, me, PROFILE_FACE);
        }
        container(
            row! {
                icon(MaterialSymbol::LOCK).extent(Length::px(14.0)).color(palette().text_muted);
                text(tr!("twitter.chats.encrypted-note")).caption().muted();
            }
            .gap(Space::TIGHT)
            .align_items(Align::Center),
        )
        .padding(Inset::xy(Space::SNUG, Space::TIGHT));
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .padding(Inset::all(Space::LOOSE))
    .fill_width()
    .any()
}

#[derive(Clone)]
struct Bubble {
    mine: bool,
    joined: bool,
    group: bool,
    status: Option<Label>,
}

fn bubble_row(
    snapshot: &ChatSnapshot,
    conversation: &ChatConversation,
    message: &Message,
    translations: &Translations,
    bubble: Bubble,
) -> Element {
    let sender = message
        .sender
        .parse::<UserId>()
        .ok()
        .and_then(|id| snapshot.users.get(&id).cloned());
    let (background, foreground) = match bubble.mine {
        true => (brand::accent(), Color::WHITE),
        false => (palette().surface_variant, palette().text),
    };
    let mut translating = None;
    let content = match &message.body {
        Body::Contents(contents) => {
            let (said, note) = match contents.text.trim().is_empty() {
                true => (contents.text.clone(), None),
                false => {
                    let item = Item::new(
                        SERVICE.slug,
                        "chat",
                        format!("{}/{}", conversation.id, message.sequence),
                    )
                    .private();
                    let Plain { text, note, menu } =
                        translations.plain(&item, &contents.text, foreground);
                    translating = menu;
                    (text, note)
                }
            };
            contents_view(
                conversation,
                message,
                contents,
                Said {
                    text: said,
                    note,
                    foreground,
                    mine: bubble.mine,
                },
            )
        }
        Body::Locked | Body::Unreadable => row! {
            icon(MaterialSymbol::LOCK).extent(Length::px(16.0)).color(foreground);
            text(tr!("twitter.chats.encrypted")).label().color(foreground);
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center)
        .any(),
        Body::Deleted => spacer().any(),
    };
    let edited = message.edited.then(|| {
        text(tr!("twitter.chats.edited"))
            .caption()
            .color(foreground)
    });
    let body = container(
        column! {
            content;
            edited;
        }
        .gap(Space::HAIR),
    )
    .padding(Inset::xy(Space::SNUG, Space::TIGHT))
    .background(background)
    .radius(Corner::Panel)
    .max_width(BUBBLE);
    let sequence = message.sequence.clone();
    let copy = message.sequence.clone();
    let reply = message.sequence.clone();
    let react = message.sequence.clone();
    let has_text = matches!(&message.body, Body::Contents(contents) if !contents.text.is_empty());
    let menu = context_area(body, move || {
        let mut items = vec![
            menu_item(tr!("twitter.reply"))
                .icon(MaterialSymbol::REPLY)
                .on_press({
                    let reply = reply.clone();
                    move |chats: &mut Chats| chats.reply_to(reply.clone())
                }),
            menu_item(tr!("twitter.chats.react"))
                .icon(MaterialSymbol::ADD_REACTION)
                .items(REACTIONS.iter().map(|emoji| {
                    let sequence = react.clone();
                    let emoji = (*emoji).to_owned();
                    menu_item(emoji.clone()).on_press(move |twitter: &mut Twitter| {
                        twitter.react_chat(sequence.clone(), emoji.clone())
                    })
                })),
        ];
        if has_text {
            let copy = copy.clone();
            items.push(
                menu_item(tr!("twitter.chats.copy"))
                    .icon(MaterialSymbol::CONTENT_COPY)
                    .on_press(move |twitter: &mut Twitter| twitter.copy_chat_text(copy.clone())),
            );
        }
        items.extend(translating.clone());
        items
    });
    let reactions = (!message.reactions.is_empty()).then(|| {
        row_of(message.reactions.iter().map(|reaction| {
            let sequence = sequence.clone();
            let emoji = reaction.emoji.clone();
            let label = match reaction.senders.len() {
                0 | 1 => reaction.emoji.clone(),
                count => format!("{} {count}", reaction.emoji),
            };
            container(text(label).caption())
                .padding(Inset::xy(Space::TIGHT, Space::HAIR))
                .background(palette().surface)
                .border(1.0, palette().outline)
                .radius(Corner::Control)
                .on_press(move |twitter: &mut Twitter| {
                    twitter.react_chat(sequence.clone(), emoji.clone())
                })
                .any()
        }))
        .gap(Space::TIGHT)
    });
    let name = (bubble.group && !bubble.mine && !bubble.joined)
        .then(|| {
            sender
                .as_ref()
                .map(|user| text(user.name.clone()).caption().muted().no_wrap())
        })
        .flatten();
    let time = timestamp(message).map(format::moment);
    let footer = bubble.status.map(|status| match &time {
        Some(time) => format!("{time} · {status}"),
        None => status.to_string(),
    });
    let menu = match time {
        Some(time) => menu.tooltip(time).any(),
        None => menu.any(),
    };
    let column = column! {
        name;
        menu;
        reactions;
        footer.map(|footer| text(footer).caption().muted().no_wrap());
    }
    .gap(Space::HAIR)
    .align_items(if bubble.mine {
        Align::End
    } else {
        Align::Start
    });
    let face = (bubble.group && !bubble.mine).then(|| match (&sender, bubble.joined) {
        (Some(user), false) => pictures::face(user, HEADER_FACE).any(),
        _ => spacer().width(HEADER_FACE).any(),
    });
    let line = match bubble.mine {
        true => row! {
            spacer().grow(1.0);
            column;
        },
        false => row! {
            face;
            column;
            spacer().grow(1.0);
        },
    };
    line.gap(Space::TIGHT)
        .align_items(Align::End)
        .padding(Inset::edges(
            if bubble.joined {
                Space::HAIR
            } else {
                Space::SNUG
            },
            Space::NONE,
            Space::NONE,
            Space::NONE,
        ))
        .fill_width()
        .any()
}

struct Said {
    text: String,
    note: Option<Element>,
    foreground: Color,
    mine: bool,
}

fn contents_view(
    conversation: &ChatConversation,
    message: &Message,
    contents: &Contents,
    said: Said,
) -> Element {
    let Said {
        text: shown,
        note,
        foreground,
        mine,
    } = said;
    let quoted = contents.reply.as_ref().map(|reply| {
        container(
            column! {
                reply.sender_name.clone().map(|name| text(name).caption().bold().color(foreground));
                text(rikka_format::truncate(reply.text.as_deref().unwrap_or_default(), PREVIEW).into_owned()).caption().color(foreground);
            }
            .gap(Space::HAIR),
        )
        .padding(Inset::xy(Space::SNUG, Space::TIGHT))
        .background(if mine { Color::rgba(1.0, 1.0, 1.0, 0.18) } else { palette().surface })
        .radius(Corner::Control)
        .fill_width()
    });
    let attachments: Vec<Element> = contents
        .attachments
        .iter()
        .enumerate()
        .map(|(index, attachment)| {
            attachment_view(conversation, message, index, attachment, foreground)
        })
        .collect();
    column! {
        quoted;
        column_of(attachments).gap(Space::TIGHT);
        (!shown.is_empty()).then(|| text(shown).color(foreground));
        note;
    }
    .gap(Space::TIGHT)
    .any()
}

fn attachment_view(
    conversation: &ChatConversation,
    message: &Message,
    index: usize,
    attachment: &Attachment,
    foreground: Color,
) -> Element {
    match attachment {
        Attachment::Media(media) if matches!(media.kind, MediaType::Image | MediaType::Gif) => {
            component_with(
                |twitter: &Twitter| twitter,
                Photo {
                    conversation: conversation.id.clone(),
                    sequence: message.sequence.clone(),
                    index,
                    media: media.clone(),
                },
                photo,
            )
        }
        Attachment::Media(media) => row! {
            icon(match media.kind {
                MediaType::Video => MaterialSymbol::MOVIE,
                MediaType::Audio => MaterialSymbol::MIC,
                _ => MaterialSymbol::DESCRIPTION,
            })
            .extent(Length::px(18.0))
            .color(foreground);
            text(media.filename.clone().unwrap_or_else(|| attachment_label(media.kind).to_string())).label().color(foreground);
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center)
        .any(),
        Attachment::Post { url: Some(url), .. } | Attachment::Link { url, .. } => {
            let link = url.clone();
            container(text(url.clone()).label().color(foreground).bold())
                .on_press(move |twitter: &mut Twitter| twitter.follow_url(link.clone()))
                .any()
        }
        _ => spacer().any(),
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Photo {
    conversation: String,
    sequence: String,
    index: usize,
    media: MediaAttachment,
}

fn photo(twitter: &Twitter, props: &Photo) -> Element {
    let (width, height) = match (props.media.width, props.media.height) {
        (Some(width), Some(height)) if width > 0 && height > 0 => {
            let scale = (PHOTO / width as f32).min(PHOTO / height as f32).min(1.0);
            (width as f32 * scale, height as f32 * scale)
        }
        _ => (PHOTO, PHOTO * 0.75),
    };
    let Some(client) = twitter.client() else {
        return spacer().size(Length::px(width), Length::px(height)).any();
    };
    let chats = client.chats().clone();
    let (conversation, sequence, index) = (
        props.conversation.clone(),
        props.sequence.clone(),
        props.index,
    );
    let key = (
        "twitter-chat-media",
        chats.me(),
        conversation.clone(),
        sequence.clone(),
        index,
    );
    let picture = fetch(key, move || async move {
        chats
            .media(conversation, sequence, index)
            .await
            .map(|bytes| pictures::Picture::from_bytes(Arc::from(bytes)))
    });
    let shown = match picture.ready().cloned() {
        Some(picture) => picture
            .image()
            .fit(ImageFit::Cover)
            .size(Length::px(width), Length::px(height))
            .any(),
        None => container(spinner())
            .center()
            .size(Length::px(width), Length::px(height))
            .background(palette().surface)
            .any(),
    };
    container(shown)
        .radius(Corner::Control)
        .clip_content()
        .any()
}

fn composer(twitter: &Twitter) -> Element {
    let chats = twitter.chats();
    let replying = twitter.chat_reply().map(|message| {
        let preview = match &message.body {
            Body::Contents(contents) => rikka_format::truncate(&contents.text, PREVIEW).into_owned(),
            _ => String::new(),
        };
        row! {
            icon(MaterialSymbol::REPLY).extent(Length::px(16.0)).color(palette().text_muted);
            text(tr!("twitter.chats.replying", text = preview.as_str())).caption().muted().no_wrap().grow(1.0);
            button(icon(MaterialSymbol::CLOSE).extent(Length::px(16.0)))
                .ghost()
                .icon_only()
                .on_press(Chats::cancel_reply)
                .tooltip(tr!("twitter.cancel"));
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center)
        .fill_width()
    });
    let editor = text_editor(chats.draft())
        .placeholder(tr!("twitter.chats.placeholder"))
        .gutter(false)
        .fits_text(36.0..=160.0)
        .on_change(Chats::typed)
        .on_submit(Twitter::send_chat)
        .grow(1.0);
    column! {
        collapsible(replying).fill_width();
        container(
            row! {
                editor;
                button(icon(MaterialSymbol::SEND).extent(Length::px(20.0)).color(brand::accent()))
                    .ghost()
                    .icon_only()
                    .enabled(chats.can_send())
                    .loading(chats.is_sending())
                    .on_press(Twitter::send_chat)
                    .tooltip(tr!("twitter.chats.send"));
            }
            .gap(Space::TIGHT)
            .align_items(Align::End),
        )
        .padding(Inset::xy(Space::SNUG, Space::TIGHT))
        .background(palette().surface_variant)
        .radius(Corner::Panel)
        .fill_width();
    }
    .gap(Space::TIGHT)
    .padding(Inset::all(Space::SNUG))
    .fill_width()
    .any()
}

pub(crate) fn finder() -> Vec<Element> {
    sheet(component(|twitter: &Twitter| twitter, finder_body))
        .width(FINDER_WIDTH)
        .centered_on(crate::desk::body())
        .keyed("twitter-chat-finder")
        .on_dismiss(Chats::close_finder)
        .with_scrim()
}

fn finder_body(twitter: &Twitter) -> Element {
    let chats = twitter.chats();
    let starting = chats.is_starting();
    let found: Vec<Element> = chats
        .found()
        .iter()
        .map(|user| {
            let chosen = Arc::clone(user);
            container(
                row! {
                    pictures::face(user, FACE);
                    column! {
                        row! {
                            text(user.name.clone()).label().bold().no_wrap().shrink(1.0);
                            badge(user, 16.0);
                        }
                        .gap(Space::TIGHT)
                        .align_items(Align::Center);
                        text(format!("@{}", user.handle)).label().muted().no_wrap();
                    }
                    .grow(1.0);
                }
                .gap(Space::SNUG)
                .align_items(Align::Center)
                .padding(Inset::xy(Space::NORMAL, Space::SNUG))
                .fill_width(),
            )
            .on_press(move |twitter: &mut Twitter| twitter.start_chat(Arc::clone(&chosen)))
            .fill_width()
            .any()
        })
        .collect();
    column! {
        row! {
            button(icon(MaterialSymbol::CLOSE).extent(Length::px(20.0)))
                .ghost()
                .icon_only()
                .on_press(Chats::close_finder)
                .tooltip(tr!("twitter.close"));
            text(tr!("twitter.chats.new")).title().bold().grow(1.0);
            starting.then(spinner);
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width();
        text_field(chats.query())
            .placeholder(tr!("twitter.chats.search-people"))
            .autofocus(true)
            .on_change(Twitter::find_people)
            .fill_width();
        scrollable(column_of(found).fill_width()).max_height(FINDER_LIST).fill_width();
    }
    .gap(Space::SNUG)
    .padding(Inset::all(Space::NORMAL))
    .fill_width()
    .any()
}
