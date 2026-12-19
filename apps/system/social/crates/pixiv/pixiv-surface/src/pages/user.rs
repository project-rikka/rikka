use pixiv_api::{Address, Profile, UserId};
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use super::grid::{self, Options};
use super::illust::share_menu;
use crate::hub::Pixiv;
use crate::nav::{Route, UserTab};
use crate::pictures;
use crate::rich::rich;
use crate::tiles::follow_button;
use social_surface::Loadable;

const COVER: f32 = 180.0;
const FACE: f32 = 88.0;

pub(crate) fn tab_label(tab: UserTab) -> Label {
    match tab {
        UserTab::Illusts => tr!("pixiv.work.illusts"),
        UserTab::Manga => tr!("pixiv.work.manga"),
        UserTab::Novels => tr!("pixiv.work.novels"),
        UserTab::Bookmarks => tr!("pixiv.nav.bookmarks"),
        UserTab::Following => tr!("pixiv.user.followed"),
    }
}

pub(crate) fn view(pixiv: &Pixiv, user: UserId, tab: UserTab) -> Element {
    let feeds = pixiv.here().feeds.seen();
    let profile = match feeds.profiles.get(&user) {
        Some(Loadable::Ready(profile)) => profile.clone(),
        Some(Loadable::Failed(error)) => {
            let body = status_page(MaterialSymbol::PERSON_OFF, error.clone())
                .tint(palette().danger)
                .action(
                    button(text(tr!("pixiv.retry")))
                        .secondary()
                        .on_press(Pixiv::refresh_top),
                )
                .fill()
                .any();
            return super::framed(pixiv, tr!("pixiv.user.title"), None, body);
        }
        _ => {
            let body = container(spinner()).center().fill().any();
            return super::framed(
                pixiv,
                tr!("pixiv.user.title"),
                None,
                motion::swap("waiting", body),
            );
        }
    };
    let Some(me) = pixiv.me_id() else {
        return spacer().any();
    };
    let Some(source) = (Route::User { user, tab }).source(me) else {
        return spacer().any();
    };
    let head = header(pixiv, &profile, tab);
    let body = grid::feed(
        pixiv,
        &source,
        Some(head),
        Options {
            ranked: false,
            empty: tr!("pixiv.feed.empty"),
        },
    );
    super::framed(pixiv, profile.user.name.clone(), None, body)
}

fn header(pixiv: &Pixiv, profile: &Profile, tab: UserTab) -> Element {
    let user = &profile.user;
    let width = super::content_width(pixiv);
    let cover = profile
        .background
        .as_deref()
        .map(|url| pictures::framed(Some(url), width, COVER, 12.0, false));
    let mine = Some(user.id) == pixiv.me_id();
    let counts = row! {
        text(tr!("pixiv.user.counts-illusts", count = &rikka_format::format_count(u64::from(profile.illusts)))).caption().muted();
        text(tr!("pixiv.user.counts-manga", count = &rikka_format::format_count(u64::from(profile.manga)))).caption().muted();
        text(tr!("pixiv.user.counts-novels", count = &rikka_format::format_count(u64::from(profile.novels)))).caption().muted();
        text(tr!("pixiv.user.counts-following", count = &rikka_format::format_count(u64::from(profile.following)))).caption().muted();
    }
    .gap(Space::NORMAL)
    .wrap_items();
    let links: Vec<Element> = [profile.webpage.clone(), profile.twitter.clone()]
        .into_iter()
        .flatten()
        .map(|url| {
            let opened = url.clone();
            button(
                row! {
                    icon(MaterialSymbol::LINK).extent(Length::px(16.0));
                    text(url).caption().no_wrap();
                }
                .gap(Space::HAIR)
                .align_items(Align::Center),
            )
            .ghost()
            .small()
            .on_press(move |pixiv: &mut Pixiv| pixiv.follow_url(opened.clone()))
            .any()
        })
        .collect();
    let picked = UserTab::ALL
        .iter()
        .position(|known| *known == tab)
        .unwrap_or(0);
    let id = user.id;
    let tabs = segmented(picked)
        .segments(UserTab::ALL.iter().map(|tab| tab_label(*tab)))
        .on_select(move |pixiv: &mut Pixiv, index: usize| {
            let tab = UserTab::ALL.get(index).copied().unwrap_or(UserTab::Illusts);
            pixiv.retab(Route::User { user: id, tab });
        });
    column! {
        cover;
        row! {
            pictures::face(user.avatar.as_deref(), &user.name, FACE);
            column! {
                row! {
                    text(user.name.clone()).display().bold().no_wrap().shrink(1.0).min_width(0.0);
                    if profile.premium {
                        icon(MaterialSymbol::WORKSPACE_PREMIUM).extent(Length::px(20.0)).color(crate::brand::medal(1));
                    }
                }
                .gap(Space::TIGHT)
                .align_items(Align::Center);
                text(format!("@{}", user.account)).label().muted();
                counts;
            }
            .gap(Space::HAIR)
            .grow(1.0)
            .min_width(0.0);
            if !mine {
                follow_button(user.id, user.followed);
            }
            share_menu(Address::User(user.id).url());
        }
        .gap(Space::NORMAL)
        .align_items(Align::Center)
        .fill_width();
        if !profile.comment.is_empty() {
            rich(&profile.comment, 14.0, ("profile", user.id.get()));
        }
        if !links.is_empty() {
            row_of(links).gap(Space::TIGHT).wrap_items();
        }
        tabs;
    }
    .gap(Space::NORMAL)
    .padding(Inset::xy(Space::NONE, Space::SNUG))
    .fill_width()
    .any()
}
