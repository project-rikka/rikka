use fanbox_api::{Address, Creator};
use fanbox_client::Feed;
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use super::cards::{follow_button, plan_row};
use super::feed::posts;
use super::{PADDING, content_width, failure, framed, waiting};
use crate::hub::Fanbox;
use crate::nav::{CreatorTab, Route};
use crate::rich::rich;
use crate::{brand, pictures};
use social_surface::Loadable;

const COVER: f32 = 200.0;
const FACE: f32 = 80.0;

pub(crate) fn view(fanbox: &Fanbox, id: &str, tab: CreatorTab) -> Element {
    let feeds = fanbox.here().feeds.seen();
    let creator = match feeds.creators.get(&id.to_owned()) {
        Some(Loadable::Ready(creator)) => creator.clone(),
        Some(Loadable::Failed(error)) => {
            return framed(fanbox, tr!("fanbox.creator.title"), failure(error));
        }
        _ => return framed(fanbox, tr!("fanbox.creator.title"), waiting()),
    };
    let head = header(fanbox, &creator, tab);
    let body = match tab {
        CreatorTab::Posts => posts(fanbox, Feed::Creator(id.to_owned()), Some(head)),
        CreatorTab::Plans => scrollable(
            column! {
                head;
                plans(fanbox, id);
            }
            .gap(Space::LOOSE)
            .padding(Inset::all(PADDING))
            .fill_width(),
        )
        .fill()
        .any(),
    };
    framed(fanbox, creator.user.name.clone(), body)
}

fn plans(fanbox: &Fanbox, id: &str) -> Element {
    match fanbox.here().feeds.seen().plans.get(&id.to_owned()) {
        Some(Loadable::Ready(plans)) if plans.is_empty() => {
            text(tr!("fanbox.plan.none")).label().muted().any()
        }
        Some(Loadable::Ready(plans)) => column_of(
            plans
                .iter()
                .map(|plan| plan_row(fanbox, plan))
                .collect::<Vec<_>>(),
        )
        .gap(Space::SNUG)
        .fill_width()
        .any(),
        Some(Loadable::Failed(error)) => text(error.clone()).caption().danger().any(),
        _ => container(spinner())
            .center()
            .padding(Inset::all(Space::LOOSE))
            .fill_width()
            .any(),
    }
}

fn header(fanbox: &Fanbox, creator: &Creator, tab: CreatorTab) -> Element {
    let width = content_width(fanbox);
    let cover = creator
        .cover
        .as_deref()
        .map(|url| pictures::framed(fanbox, Some(url), width, COVER, 12.0));
    let links: Vec<Element> = creator
        .links
        .iter()
        .map(|url| {
            let opened = url.clone();
            button(
                row! {
                    icon(MaterialSymbol::LINK).extent(Length::px(16.0));
                    text(url.clone()).caption().no_wrap();
                }
                .gap(Space::HAIR)
                .align_items(Align::Center),
            )
            .ghost()
            .small()
            .on_press(move |fanbox: &mut Fanbox| fanbox.follow_url(opened.clone()))
            .any()
        })
        .collect();
    let id = creator.id.clone();
    let picked = match tab {
        CreatorTab::Posts => 0,
        CreatorTab::Plans => 1,
    };
    let plans_url = Address::Plans(creator.id.clone()).url();
    column! {
        cover;
        row! {
            pictures::face(creator.user.icon.as_deref(), &creator.user.name, FACE);
            column! {
                text(creator.user.name.clone()).display().bold().no_wrap();
                text(format!("@{}", creator.id)).label().muted();
            }
            .gap(Space::HAIR)
            .grow(1.0)
            .min_width(0.0);
            if creator.supported {
                container(text(tr!("fanbox.creator.supporting")).caption().bold().color(brand::on_accent()))
                    .padding(Inset::xy(Space::SNUG, Space::HAIR))
                    .background(brand::accent())
                    .radius(Corner::Control);
            }
            follow_button(creator.user.id.clone(), creator.followed);
            button(text(tr!("fanbox.post.support")))
                .primary()
                .on_press(move |fanbox: &mut Fanbox| fanbox.open_in_browser(plans_url.clone()))
                .tooltip(tr!("fanbox.plan.browser"));
        }
        .gap(Space::NORMAL)
        .align_items(Align::Center)
        .fill_width();
        if !creator.description.is_empty() {
            rich(&creator.description, 14.0, ("creator", creator.id.clone()));
        }
        if !links.is_empty() {
            row_of(links).gap(Space::TIGHT).wrap_items();
        }
        segmented(picked)
            .segments([tr!("fanbox.creator.posts"), tr!("fanbox.creator.plans")])
            .on_select(move |fanbox: &mut Fanbox, index: usize| {
                let tab = if index == 1 { CreatorTab::Plans } else { CreatorTab::Posts };
                fanbox.retab(Route::Creator { id: id.clone(), tab });
            });
    }
    .gap(Space::NORMAL)
    .fill_width()
    .any()
}
