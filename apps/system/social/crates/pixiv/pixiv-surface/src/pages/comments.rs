use pixiv_api::{Comment, Subject, UserId};
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::hub::Pixiv;
use crate::nav::{Route, UserTab};
use crate::rich::rich;
use crate::{brand, format, pictures};
use social_surface::Loadable;

const FACE: f32 = 32.0;
const STAMP: f32 = 64.0;
const SHOWN_STAMP: f32 = 96.0;
const REPLY_INDENT: f32 = 44.0;
const COMMENT_LIMIT: usize = 140;

pub(crate) fn section(pixiv: &Pixiv, subject: Subject, total: u64) -> Element {
    let thread = pixiv.here().feeds.thread(&subject);
    let me = pixiv.me_id();
    let mut rows: Vec<Element> = Vec::new();
    if let Some(thread) = thread {
        for comment in &thread.comments {
            rows.push(comment_row(subject, comment, me, false));
            match thread.replies.get(&comment.id) {
                Some(Loadable::Ready(replies)) => {
                    for reply in replies {
                        rows.push(comment_row(subject, reply, me, true));
                    }
                }
                Some(Loadable::Loading) => rows.push(
                    container(spinner())
                        .padding(Inset::exact(0.0, 0.0, 0.0, REPLY_INDENT))
                        .any(),
                ),
                Some(Loadable::Failed(error)) => {
                    rows.push(text(error.clone()).caption().danger().any());
                }
                None => {}
            }
        }
        if thread.loading {
            rows.push(
                container(spinner())
                    .center()
                    .padding(Inset::all(Space::NORMAL))
                    .fill_width()
                    .any(),
            );
        } else if let Some(error) = &thread.error {
            rows.push(
                row! {
                    text(error.clone()).caption().danger().grow(1.0);
                    button(text(tr!("pixiv.retry"))).secondary().small()
                        .on_press(move |pixiv: &mut Pixiv| pixiv.load_thread(subject, true));
                }
                .gap(Space::SNUG)
                .align_items(Align::Center)
                .fill_width()
                .any(),
            );
        } else if thread.next.is_some() {
            rows.push(
                button(text(tr!("pixiv.comments.more")))
                    .ghost()
                    .on_press(move |pixiv: &mut Pixiv| pixiv.load_thread(subject, true))
                    .any(),
            );
        } else if thread.comments.is_empty() {
            rows.push(text(tr!("pixiv.comments.none")).label().muted().any());
        }
    }
    column! {
        text(tr!("pixiv.comments.title", count = &rikka_format::format_count(total))).title().bold();
        composer(pixiv, subject);
        column_of(rows).gap(Space::SNUG).fill_width();
    }
    .gap(Space::NORMAL)
    .fill_width()
    .any()
}

fn composer(pixiv: &Pixiv, subject: Subject) -> Element {
    let composer = &pixiv.here().composer;
    let replying = composer
        .replying
        .as_ref()
        .filter(|replying| replying.subject == subject)
        .and_then(|replying| replying.parent.clone());
    let sending = *composer.sending;
    let stamps = (*composer.stamps).then(|| stamp_picker(pixiv, subject));
    let me = pixiv.me().cloned();
    let replying_line = replying.map(|(_, name)| {
        row! {
            icon(MaterialSymbol::REPLY).extent(Length::px(16.0)).color(palette().text_muted);
            text(tr!("pixiv.comments.replying", name = name.as_str())).caption().muted().grow(1.0);
            button(icon(MaterialSymbol::CLOSE).extent(Length::px(16.0)))
                .ghost()
                .icon_only()
                .small()
                .on_press(move |pixiv: &mut Pixiv| pixiv.cancel_reply(subject))
                .tooltip(tr!("pixiv.cancel"));
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center)
        .fill_width()
    });
    column! {
        collapsible(replying_line).fill_width();
        row! {
            me.map(|me| pictures::face(me.avatar.as_deref(), &me.name, FACE));
            text_field(&composer.draft)
                .placeholder(tr!("pixiv.comments.placeholder"))
                .max_len(COMMENT_LIMIT)
                .enabled(!sending)
                .on_submit(move |pixiv: &mut Pixiv| pixiv.send_comment(subject))
                .grow(1.0);
            button(icon(MaterialSymbol::MOOD).extent(Length::px(20.0)))
                .ghost()
                .icon_only()
                .on_press(Pixiv::toggle_stamps)
                .tooltip(tr!("pixiv.comments.stamps"));
            button(text(tr!("pixiv.comments.send")))
                .primary()
                .enabled(!sending)
                .on_press(move |pixiv: &mut Pixiv| pixiv.send_comment(subject));
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width();
        collapsible(stamps).fill_width();
    }
    .gap(Space::TIGHT)
    .fill_width()
    .any()
}

fn stamp_picker(pixiv: &Pixiv, subject: Subject) -> Element {
    let Some(stamps) = pixiv.stamps() else {
        return container(spinner())
            .center()
            .padding(Inset::all(Space::NORMAL))
            .fill_width()
            .any();
    };
    let cells: Vec<Element> = stamps
        .iter()
        .map(|stamp| {
            let id = stamp.id;
            let picture = match pictures::fetched(&stamp.url) {
                Some(bytes) => image(bytes)
                    .fit(ImageFit::Contain)
                    .size(Length::px(STAMP), Length::px(STAMP))
                    .any(),
                None => spacer().size(Length::px(STAMP), Length::px(STAMP)).any(),
            };
            button(picture)
                .ghost()
                .on_press(move |pixiv: &mut Pixiv| pixiv.send_stamp(subject, id))
                .any()
        })
        .collect();
    container(row_of(cells).gap(Space::TIGHT).wrap_items().fill_width())
        .padding(Inset::all(Space::SNUG))
        .background(palette().surface)
        .border(1.0, palette().outline)
        .radius(Corner::Panel)
        .fill_width()
        .any()
}

fn comment_row(subject: Subject, comment: &Comment, me: Option<UserId>, reply: bool) -> Element {
    let user = comment.user.clone();
    let author = user.id;
    let body = match &comment.stamp {
        Some(stamp) => match pictures::fetched(&stamp.url) {
            Some(bytes) => image(bytes)
                .fit(ImageFit::Contain)
                .size(Length::px(SHOWN_STAMP), Length::px(SHOWN_STAMP))
                .any(),
            None => spacer()
                .size(Length::px(SHOWN_STAMP), Length::px(SHOWN_STAMP))
                .any(),
        },
        None => rich(&comment.text, 14.0, ("comment", comment.id.get())),
    };
    let id = comment.id;
    let name = user.name.clone();
    let mut actions: Vec<Element> = vec![
        button(text(tr!("pixiv.comments.reply")).caption())
            .ghost()
            .small()
            .on_press(move |pixiv: &mut Pixiv| pixiv.reply_to(subject, Some((id, name.clone()))))
            .any(),
    ];
    if comment.has_replies && !reply {
        actions.push(
            button(
                text(tr!("pixiv.comments.replies"))
                    .caption()
                    .color(brand::accent()),
            )
            .ghost()
            .small()
            .on_press(move |pixiv: &mut Pixiv| pixiv.toggle_replies(subject, id))
            .any(),
        );
    }
    if Some(author) == me {
        actions.push(
            button(text(tr!("pixiv.comments.delete")).caption())
                .ghost()
                .small()
                .on_press(move |pixiv: &mut Pixiv| pixiv.delete_comment(subject, id))
                .any(),
        );
    }
    let face = container(pictures::face(user.avatar.as_deref(), &user.name, FACE)).on_press(
        move |pixiv: &mut Pixiv| {
            pixiv.open(Route::User {
                user: author,
                tab: UserTab::Illusts,
            })
        },
    );
    row! {
        face;
        column! {
            row! {
                text(user.name.clone()).label().semibold().no_wrap().shrink(1.0).min_width(0.0);
                text(format::since(comment.at)).caption().muted().no_wrap();
            }
            .gap(Space::SNUG)
            .align_items(Align::Center);
            body;
            row_of(actions).gap(Space::HAIR);
        }
        .gap(Space::HAIR)
        .grow(1.0)
        .min_width(0.0);
    }
    .gap(Space::SNUG)
    .align_items(Align::Start)
    .padding(Inset::exact(
        0.0,
        0.0,
        0.0,
        if reply { REPLY_INDENT } else { 0.0 },
    ))
    .fill_width()
    .any()
}
