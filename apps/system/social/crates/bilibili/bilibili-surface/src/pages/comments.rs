use bilibili_api::{Comment, CommentSort, Thread};
use rikka_app::prelude::*;
use rikka_widgets::{column, row};
use social_surface::{Loadable, Translations};

use crate::hub::Bili;
use crate::translation;
use crate::{brand, pictures, wording};

const FACE: f32 = 36.0;
const REPLY_FACE: f32 = 24.0;
const REPLY_INDENT: f32 = 48.0;
const EMOTE: f32 = 20.0;
const LARGE_EMOTE: f32 = 64.0;
const PICTURE: f32 = 160.0;
const MOST_COMMENT: usize = 1000;

pub(crate) fn section(bili: &Bili, thread: Thread) -> Element {
    let discussion = bili.here().feeds.discussion(&thread);
    let me = bili.me_id();
    let translations = &bili.translations;
    let sort = discussion.map_or(CommentSort::Hot, |discussion| discussion.sort);
    let count = discussion.map_or(0, |discussion| discussion.count);
    let mut rows: Vec<Element> = Vec::new();
    if let Some(discussion) = discussion {
        for comment in &discussion.comments {
            rows.push(comment_view(translations, comment, me, false));
            match discussion.replies.get(&comment.rpid) {
                Some(Loadable::Ready(page)) => {
                    for reply in &page.replies {
                        rows.push(indented(comment_view(translations, reply, me, true)));
                    }
                    if page.more {
                        let (root, next) = (comment.rpid, page.page + 1);
                        rows.push(indented(
                            button(text(tr!("bilibili.comments.more-replies")))
                                .ghost()
                                .small()
                                .on_press(move |bili: &mut Bili| {
                                    bili.more_replies(thread, root, next)
                                })
                                .any(),
                        ));
                    }
                }
                Some(Loadable::Loading) => rows.push(indented(spinner().any())),
                Some(Loadable::Failed(error)) => {
                    rows.push(indented(text(error.clone()).caption().danger().any()))
                }
                None => {
                    for reply in &comment.replies {
                        rows.push(indented(comment_view(translations, reply, me, true)));
                    }
                }
            }
            if comment.reply_count > comment.replies.len() as u64
                || discussion.replies.contains_key(&comment.rpid)
            {
                let root = comment.rpid;
                let open = discussion.replies.contains_key(&root);
                rows.push(indented(
                    button(text(match open {
                        true => tr!("bilibili.comments.hide-replies"),
                        false => tr!(
                            "bilibili.comments.replies",
                            count = wording::count(comment.reply_count).as_str()
                        ),
                    }))
                    .ghost()
                    .small()
                    .on_press(move |bili: &mut Bili| bili.toggle_replies(thread, root))
                    .any(),
                ));
            }
        }
        if discussion.loading {
            rows.push(super::loading());
        } else if let Some(error) = &discussion.error {
            rows.push(super::failed(error.clone(), move |bili: &mut Bili| {
                bili.load_comments(thread, true)
            }));
        } else if discussion.closed {
            rows.push(text(tr!("bilibili.comments.closed")).label().muted().any());
        } else if discussion.next.is_some() {
            rows.push(
                button(text(tr!("bilibili.comments.more")))
                    .ghost()
                    .on_press(move |bili: &mut Bili| bili.load_comments(thread, true))
                    .any(),
            );
        } else if discussion.comments.is_empty() {
            rows.push(text(tr!("bilibili.comments.none")).label().muted().any());
        }
    } else {
        rows.push(super::loading());
    }
    let picked = match sort {
        CommentSort::Hot => 0,
        CommentSort::Time => 1,
    };
    column! {
        row! {
            text(tr!("bilibili.comments.title", count = wording::count(count).as_str())).title().bold().grow(1.0);
            segmented(picked)
                .segments([tr!("bilibili.comments.hot"), tr!("bilibili.comments.newest")])
                .on_select(move |bili: &mut Bili, index: usize| {
                    bili.sort_comments(thread, if index == 0 { CommentSort::Hot } else { CommentSort::Time })
                });
        }
        .gap(Space::NORMAL)
        .align_items(Align::Center)
        .fill_width();
        composer(bili, thread);
        column_of(rows).gap(Space::NORMAL).fill_width();
    }
    .gap(Space::NORMAL)
    .fill_width()
    .any()
}

fn indented(element: Element) -> Element {
    container(element)
        .padding(Inset::edges(
            Space::NONE,
            Space::NONE,
            Space::NONE,
            REPLY_INDENT,
        ))
        .fill_width()
        .any()
}

fn composer(bili: &Bili, thread: Thread) -> Element {
    let Some(me) = bili.me().cloned() else {
        return container(
            button(text(tr!("bilibili.comments.sign-in")))
                .secondary()
                .on_press(Bili::sign_in),
        )
        .any();
    };
    let composer = &bili.here().composer;
    let replying = composer
        .replying
        .as_ref()
        .filter(|replying| replying.thread == thread)
        .map(|replying| replying.name.clone());
    let sending = *composer.sending;
    let replying_line = replying.map(|name| {
        row! {
            icon(MaterialSymbol::REPLY).extent(Length::px(16.0)).color(palette().text_muted);
            text(tr!("bilibili.comments.replying", name = name.as_str())).caption().muted().grow(1.0);
            button(icon(MaterialSymbol::CLOSE).extent(Length::px(16.0)))
                .ghost()
                .icon_only()
                .small()
                .on_press(Bili::cancel_reply)
                .tooltip(tr!("bilibili.cancel"));
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center)
        .fill_width()
    });
    column! {
        collapsible(replying_line).fill_width();
        row! {
            pictures::face(&me.face, &me.name, FACE);
            text_field(&composer.draft)
                .placeholder(tr!("bilibili.comments.placeholder"))
                .max_len(MOST_COMMENT)
                .enabled(!sending)
                .on_submit(move |bili: &mut Bili| bili.send_comment(thread))
                .grow(1.0);
            button(text(tr!("bilibili.comments.send")))
                .primary()
                .enabled(!sending)
                .on_press(move |bili: &mut Bili| bili.send_comment(thread));
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width();
    }
    .gap(Space::TIGHT)
    .fill_width()
    .any()
}

fn content(translations: &Translations, comment: &Comment) -> Element {
    if let Some(emote) = comment.content.only_emote() {
        let side = if emote.large {
            LARGE_EMOTE
        } else {
            LARGE_EMOTE * 0.75
        };
        return pictures::emote(&emote.url, side);
    }
    let emote_texts: Vec<&str> = comment
        .content
        .emotes
        .iter()
        .map(|emote| emote.text.as_str())
        .collect();
    let rendered = translation::rich(
        translations,
        &translation::comment_item(comment.rpid.get()),
        &comment.content.rich,
        &emote_texts,
    );
    let emotes: Vec<Element> = comment
        .content
        .emotes
        .iter()
        .filter(|emote| comment.content.rich.text().contains(emote.text.as_str()))
        .map(|emote| {
            pictures::emote(&emote.url, EMOTE)
                .tooltip(emote.text.clone())
                .any()
        })
        .collect();
    let pictures: Vec<Element> = comment
        .content
        .pictures
        .iter()
        .map(|picture| pictures::natural(&picture.url, PICTURE, (picture.width, picture.height)))
        .collect();
    column! {
        rendered.body;
        rendered.note;
        if !emotes.is_empty() {
            row_of(emotes).gap(Space::HAIR).wrap_items();
        }
        if !pictures.is_empty() {
            row_of(pictures).gap(Space::TIGHT).wrap_items();
        }
    }
    .gap(Space::TIGHT)
    .fill_width()
    .any()
}

fn comment_view(
    translations: &Translations,
    comment: &Comment,
    me: Option<bilibili_api::Mid>,
    reply: bool,
) -> Element {
    let author = comment.member.owner.clone();
    let mid = author.mid;
    let face = if reply { REPLY_FACE } else { FACE };
    let liked = comment.liked;
    let (liking, replying) = (comment.clone(), comment.clone());
    let (thread, rpid) = (comment.thread, comment.rpid);
    let mine = me == Some(mid);
    let meta = [Some(wording::since(comment.sent)), comment.location.clone()]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
    row! {
        container(pictures::face(&author.face, &author.name, face)).on_press(move |bili: &mut Bili| bili.open_user(mid));
        column! {
            row! {
                text(author.name.clone())
                    .label()
                    .semibold()
                    .color(if comment.member.premium { brand::accent() } else { palette().text })
                    .no_wrap();
                if comment.member.level > 0 {
                    text(format!("Lv{}", comment.member.level)).caption().color(brand::link());
                }
                if comment.pinned {
                    text(tr!("bilibili.comments.pinned")).caption().color(brand::accent());
                }
            }
            .gap(Space::TIGHT)
            .align_items(Align::Center);
            content(translations, comment);
            row! {
                text(meta).caption().muted().no_wrap();
                button(row! {
                    icon(MaterialSymbol::THUMB_UP).extent(Length::px(16.0)).color(if liked { brand::accent() } else { palette().text_muted });
                    if comment.likes > 0 {
                        text(wording::count(comment.likes)).caption().tabular();
                    }
                }
                .gap(Space::HAIR)
                .align_items(Align::Center))
                .ghost()
                .small()
                .on_press(move |bili: &mut Bili| bili.like_comment(&liking))
                .tooltip(tr!("bilibili.comments.like"));
                button(text(tr!("bilibili.comments.reply")).caption())
                    .ghost()
                    .small()
                    .on_press(move |bili: &mut Bili| bili.reply_to(&replying));
                if mine {
                    button(text(tr!("bilibili.comments.delete")).caption())
                        .ghost()
                        .small()
                        .on_press(move |bili: &mut Bili| bili.delete_comment(thread, rpid));
                }
                if comment.up_liked {
                    text(tr!("bilibili.comments.up-liked")).caption().color(brand::accent()).no_wrap();
                }
            }
            .gap(Space::SNUG)
            .align_items(Align::Center);
        }
        .gap(Space::TIGHT)
        .grow(1.0)
        .min_width(0.0);
    }
    .gap(Space::NORMAL)
    .align_items(Align::Start)
    .fill_width()
    .any()
}
