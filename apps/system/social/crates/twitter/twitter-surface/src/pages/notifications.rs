use rikka_app::prelude::*;
use rikka_widgets::{column, row};
use twitter_core::{Notification, NotificationKind};

use crate::app::Twitter;
use crate::posts::rich;
use crate::{brand, format, pictures};

const FACE: f32 = 32.0;
const SHOWN_FACES: usize = 8;
const GUTTER: f32 = 40.0;
const SNIPPET: usize = 160;
const UNREAD_TINT: f32 = 0.08;

pub(crate) fn notification_row(notification: &Notification) -> Element {
    let (symbol, color) = kind_icon(notification.kind);
    let faces = notification.users.iter().take(SHOWN_FACES).map(|user| {
        let handle = user.handle.clone();
        container(pictures::face(user, FACE))
            .focusless()
            .on_press(move |twitter: &mut Twitter| twitter.open_profile(handle.clone()))
            .any()
    });
    let target = notification.tweets.first().cloned();
    let snippet = target.as_ref().map(|tweet| {
        text(rikka_format::truncate(tweet.text.text(), SNIPPET).into_owned())
            .label()
            .muted()
            .fill_width()
    });
    let url = notification.url.clone();
    let opened = target.as_ref().map(|tweet| tweet.id);
    let first_user = notification.users.first().map(|user| user.handle.clone());
    let at = notification.at.map(format::since);
    let body = row! {
        container(icon(symbol).extent(Length::px(28.0)).color(color))
            .align_x(Align::End)
            .width(GUTTER);
        column! {
            row_of(faces).gap(Space::TIGHT);
            row! {
                container(rich(&notification.message, 15.0, rikka_ui::hash_of(&notification.id))).grow(1.0);
                if let Some(at) = at {
                    text(at).caption().muted().no_wrap();
                }
            }
            .gap(Space::SNUG)
            .fill_width();
            snippet;
        }
        .gap(Space::SNUG)
        .grow(1.0);
    }
    .gap(Space::SNUG)
    .padding(Inset::all(Space::NORMAL))
    .fill_width();
    let cell = container(body)
        .background(match notification.unread {
            true => brand::accent().with_alpha(UNREAD_TINT),
            false => Color::TRANSPARENT,
        })
        .on_press(
            move |twitter: &mut Twitter| match (opened, &first_user, &url) {
                (Some(tweet), _, _) => twitter.open_tweet(tweet),
                (None, Some(handle), _) => twitter.open_profile(handle.clone()),
                (None, None, Some(url)) => twitter.follow_url(url.clone()),
                (None, None, None) => {}
            },
        )
        .fill_width();
    column_of([cell.any(), rule().any()]).fill_width().any()
}

fn kind_icon(kind: NotificationKind) -> (MaterialSymbol, Color) {
    match kind {
        NotificationKind::Like => (MaterialSymbol::FAVORITE, brand::like()),
        NotificationKind::Repost => (MaterialSymbol::REPEAT, brand::repost()),
        NotificationKind::Follow => (MaterialSymbol::PERSON, brand::accent()),
        NotificationKind::Mention | NotificationKind::Reply => {
            (MaterialSymbol::ALTERNATE_EMAIL, brand::accent())
        }
        NotificationKind::Quote => (MaterialSymbol::FORMAT_QUOTE, brand::accent()),
        NotificationKind::Alert => (MaterialSymbol::NOTIFICATIONS, brand::accent()),
        NotificationKind::Milestone => (MaterialSymbol::CELEBRATION, brand::accent()),
        NotificationKind::Security => (MaterialSymbol::SHIELD, palette().danger),
        NotificationKind::Live => (MaterialSymbol::MIC, brand::accent()),
        NotificationKind::List => (MaterialSymbol::LIST_ALT, brand::accent()),
        NotificationKind::Community => (MaterialSymbol::GROUPS, brand::accent()),
        NotificationKind::Other => (MaterialSymbol::NOTIFICATIONS, palette().text_muted),
    }
}
