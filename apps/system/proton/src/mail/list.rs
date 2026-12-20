use std::sync::Arc;

use proton_mailbox::Row;

use rikka_app::prelude::*;
use rikka_ui::hash_of;
use rikka_widgets::{column, row};

use crate::mail::Mail;
use crate::{pane, wording};

const ROW: f32 = 74.0;

pub(crate) fn toolbar(mail: &Mail) -> impl View {
    let unread = mail.is_unread_only();

    pane::toolbar(
        row! {
            search_field(mail.search())
                .placeholder(tr!("proton.mail.search"))
                .claims_focus(mail.seeking.is_active())
                .on_blur(|mail: &mut Mail| mail.seeking.end())
                .control_size(ControlSize::Small)
                .on_change(|mail: &mut Mail| mail.look())
                .grow(1.0);
            button(
                icon(match unread {
                    true => MaterialSymbol::MARK_EMAIL_UNREAD,
                    false => MaterialSymbol::DRAFTS,
                })
                .extent(Length::px(15.0))
                .color(match unread {
                    true => palette().accent,
                    false => palette().text,
                }),
            )
            .ghost()
            .small()
            .icon_only()
            .on_press(move |mail: &mut Mail| mail.only_unread(!unread));
            button(icon(MaterialSymbol::REFRESH).extent(Length::px(15.0)))
                .ghost()
                .small()
                .icon_only()
                .loading(mail.is_busy())
                .on_press(|mail: &mut Mail| mail.refresh());
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width(),
    )
}

pub(crate) fn view(mail: &Mail) -> Element {
    page_stack(mail.folder_at().unwrap_or_default(), rows(mail))
        .named(mail.mailbox().shown().as_str())
        .build()
}

fn rows(mail: &Mail) -> Element {
    let rows = Arc::clone(mail.mailbox().rows());
    let recipients = mail.mailbox().kind().shows_recipients();

    if rows.is_empty() {
        return match mail.is_busy() {
            true => motion::swap("reading", pane::working(tr!("proton.mail.reading-list"))),
            false => motion::swap(
                "empty",
                status_page(MaterialSymbol::INBOX, tr!("proton.mail.no-messages")).fill(),
            ),
        };
    }

    let selected = mail.selected();
    let count = rows.len();
    let named = Arc::clone(&rows);
    let more = mail.is_busy().then(|| {
        container(
            row! {
                spinner().extent(Length::px(13.0));
                text(tr!("proton.mail.reading-list")).caption().muted();
            }
            .gap(Space::SNUG)
            .align_items(Align::Center),
        )
        .padding(Space::SNUG)
        .center()
        .fill_width()
    });

    let listed = column! {
        lazy_column(count, move |slot| {
            cell(&rows[slot.index], recipients)
                .fill_width()
                .height(ROW)
        })
        .uniform(ROW)
        .gap(Space::HAIR)
        .padding(Inset::xy(6.0, 4.0))
        .selected(selected)
        .lit(true)
        .named(move |at| hash_of(&named[at].id))
        .orders_by(mail.mailbox().query())
        .place(mail.place())
        .shows(mail.mailbox().shown().as_str())
        .on_select(|mail: &mut Mail, at: usize| mail.select(at))
        .on_visible(|mail: &mut Mail, shown: std::ops::Range<usize>| {
            if shown.end + 8 >= mail.mailbox().rows().len() {
                mail.more();
            } else {
                skip_view();
            }
        })
        .grow(1.0)
        .fill_width();
        collapsible(more).fill_width();
    }
    .fill();
    motion::swap("rows", listed)
}

fn cell(row: &Row, recipients: bool) -> Container {
    let ink = match row.unread {
        true => palette().text,
        false => palette().text_muted,
    };
    let party = match row.party().is_empty() {
        true => tr!("proton.mail.nobody").as_str().to_owned(),
        false => row.party(),
    };
    let subject = match row.named().is_empty() {
        true => tr!("proton.mail.no-subject").as_str().to_owned(),
        false => row.named().to_owned(),
    };

    container(
        column! {
            row! {
                if row.unread {
                    container(spacer())
                        .background(palette().accent)
                        .radius(Corner::Detail)
                        .size(7.0, 7.0);
                }
                text(party)
                    .label()
                    .color(ink)
                    .weight(match row.unread {
                        true => Weight::SEMI_BOLD,
                        false => Weight::NORMAL,
                    })
                    .no_wrap()
                    .grow(1.0);
                if row.count > 1 {
                    badge(row.count.to_string());
                }
                text(wording::moment(row.time)).caption().muted().no_wrap();
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .fill_width();
            row! {
                text(subject).caption().color(ink).no_wrap().grow(1.0);
                if row.starred {
                    icon(MaterialSymbol::STAR)
                        .filled()
                        .extent(Length::px(13.0))
                        .color(palette().warning);
                }
                if row.attachments {
                    icon(MaterialSymbol::ATTACH_FILE)
                        .extent(Length::px(13.0))
                        .color(palette().text_muted);
                }
                if row.draft && !recipients {
                    badge(tr!("proton.mail.draft")).tint(palette().accent);
                }
            }
            .gap(Space::TIGHT)
            .align_items(Align::Center)
            .fill_width();
        }
        .gap(Space::TIGHT)
        .fill_width(),
    )
    .padding(Inset::xy(12.0, 10.0))
    .fill_width()
}
