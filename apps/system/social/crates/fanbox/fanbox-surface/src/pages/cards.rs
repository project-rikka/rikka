use std::sync::Arc;

use fanbox_api::{Creator, Plan, Post};
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::hub::Fanbox;
use crate::nav::{CreatorTab, Route};
use crate::{brand, pictures};

pub(crate) const COVER_RATIO: f32 = 630.0 / 1200.0;
pub(crate) const CARD_CAPTION: f32 = 96.0;
const FACE: f32 = 24.0;
const RADIUS: f32 = 10.0;
const CREATOR_FACE: f32 = 48.0;

pub(crate) fn fee_chip(fee: u32) -> Element {
    let (label, tint) = match fee {
        0 => (tr!("fanbox.post.free"), palette().text_muted),
        fee => (
            tr!("fanbox.post.fee", fee = i64::from(fee)),
            brand::accent(),
        ),
    };
    container(
        text(label)
            .caption()
            .bold()
            .color(brand::on_accent())
            .no_wrap(),
    )
    .padding(Inset::xy(Space::TIGHT, Space::HAIR))
    .background(tint)
    .radius(Corner::Control)
    .any()
}

fn veiled(width: f32, height: f32) -> Element {
    container(
        column! {
            icon(MaterialSymbol::VISIBILITY_OFF).extent(Length::px(24.0)).color(Color::WHITE);
            text(tr!("fanbox.post.reveal")).caption().color(Color::WHITE);
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center),
    )
    .center()
    .background(Color::BLACK.with_alpha(0.75))
    .size(Length::px(width), Length::px(height))
    .position(0.0, 0.0)
    .any()
}

pub(crate) fn post_card(fanbox: &Fanbox, post: &Arc<Post>, width: f32) -> Element {
    let height = width * COVER_RATIO;
    let hidden = post.adult && !fanbox.is_revealed(&post.id);
    let mut layers = vec![match hidden {
        true => container(spacer())
            .background(palette().surface_variant)
            .radius(RADIUS)
            .size(Length::px(width), Length::px(height))
            .any(),
        false => pictures::framed(fanbox, post.cover.as_deref(), width, height, RADIUS),
    }];
    if hidden {
        layers.push(veiled(width, height));
    }
    if post.restricted {
        layers.push(
            container(
                row! {
                    icon(MaterialSymbol::LOCK).extent(Length::px(14.0)).color(Color::WHITE);
                    text(tr!("fanbox.post.locked")).caption().bold().color(Color::WHITE).no_wrap();
                }
                .gap(Space::HAIR)
                .align_items(Align::Center),
            )
            .padding(Inset::xy(Space::TIGHT, Space::HAIR))
            .background(Color::BLACK.with_alpha(0.6))
            .radius(Corner::Control)
            .pinned(Pin::TopEnd, Space::SNUG.px(), Space::SNUG.px())
            .any(),
        );
    }
    layers.push(
        fee_chip(post.fee)
            .pinned(Pin::TopStart, Space::SNUG.px(), Space::SNUG.px())
            .any(),
    );
    let id = post.id.clone();
    let creator = post.creator.clone();
    let opened = Route::Post {
        creator: Some(creator.clone()),
        id: id.clone(),
    };
    let author = post.author.clone();
    let liked = post.liked;
    let likes = post.likes;
    let comments = post.comments;
    let picture = container(column_of(layers).size(Length::px(width), Length::px(height)))
        .radius(RADIUS)
        .on_press(move |fanbox: &mut Fanbox| match hidden {
            true => fanbox.reveal(id.clone()),
            false => fanbox.open(opened.clone()),
        });
    let opened = Route::Post {
        creator: Some(creator.clone()),
        id: post.id.clone(),
    };
    column! {
        picture;
        container(
            column! {
                text(post.title.clone()).label().bold().no_wrap();
                container(
                    row! {
                        pictures::face(author.icon.as_deref(), &author.name, FACE);
                        text(author.name.clone()).caption().muted().no_wrap().shrink(1.0).min_width(0.0);
                    }
                    .gap(Space::TIGHT)
                    .align_items(Align::Center),
                )
                .on_press(move |fanbox: &mut Fanbox| {
                    fanbox.open(Route::Creator {
                        id: creator.clone(),
                        tab: CreatorTab::Posts,
                    })
                });
                row! {
                    text(social_surface::time::since(post.published)).caption().muted();
                    spacer().grow(1.0);
                    icon(MaterialSymbol::FAVORITE)
                        .extent(Length::px(14.0))
                        .color(if liked { brand::like() } else { palette().text_muted });
                    motion::roll(likes, text(rikka_format::format_count(likes)).caption().muted().tabular());
                    icon(MaterialSymbol::CHAT_BUBBLE).extent(Length::px(14.0)).color(palette().text_muted);
                    text(rikka_format::format_count(comments)).caption().muted().tabular();
                }
                .gap(Space::TIGHT)
                .align_items(Align::Center)
                .fill_width();
            }
            .gap(Space::HAIR)
            .fill_width(),
        )
        .padding(Inset::xy(Space::HAIR, Space::SNUG))
        .height(CARD_CAPTION)
        .on_press(move |fanbox: &mut Fanbox| fanbox.open(opened.clone()));
    }
    .width(width)
    .any()
}

pub(crate) fn follow_button(user: String, followed: bool) -> Element {
    let face = match followed {
        true => button(text(tr!("fanbox.creator.following")))
            .secondary()
            .small(),
        false => button(text(tr!("fanbox.creator.follow"))).primary().small(),
    };
    motion::swap(
        followed,
        face.on_press(move |fanbox: &mut Fanbox| fanbox.follow(user.clone(), !followed)),
    )
}

pub(crate) fn creator_row(fanbox: &Fanbox, creator: &Creator) -> Element {
    let id = creator.id.clone();
    let showcase: Vec<Element> = creator
        .showcase
        .iter()
        .take(3)
        .map(|url| pictures::framed(fanbox, Some(url), 88.0, 88.0, 8.0))
        .collect();
    container(
        column! {
            row! {
                pictures::face(creator.user.icon.as_deref(), &creator.user.name, CREATOR_FACE);
                column! {
                    text(creator.user.name.clone()).label().bold().no_wrap();
                    text(format!("@{}", creator.id)).caption().muted().no_wrap();
                }
                .grow(1.0)
                .min_width(0.0);
                if creator.supported {
                    container(text(tr!("fanbox.creator.supporting")).caption().bold().color(brand::on_accent()))
                        .padding(Inset::xy(Space::TIGHT, Space::HAIR))
                        .background(brand::accent())
                        .radius(Corner::Control);
                }
                follow_button(creator.user.id.clone(), creator.followed);
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .fill_width();
            if !creator.description.is_empty() {
                text(creator.description.text().lines().next().unwrap_or_default().to_owned()).caption().muted().no_wrap();
            }
            if !showcase.is_empty() {
                row_of(showcase).gap(Space::TIGHT);
            }
        }
        .gap(Space::SNUG)
        .padding(Inset::all(Space::NORMAL))
        .fill_width(),
    )
    .radius(Corner::Panel)
    .on_press(move |fanbox: &mut Fanbox| {
        fanbox.open(Route::Creator {
            id: id.clone(),
            tab: CreatorTab::Posts,
        })
    })
    .fill_width()
    .any()
}

pub(crate) fn plan_row(fanbox: &Fanbox, plan: &Plan) -> Element {
    let creator = plan.creator.clone();
    let url = fanbox_api::Address::Plans(plan.creator.clone()).url();
    let name = plan.user.as_ref().map(|user| user.name.clone());
    row! {
        pictures::framed(fanbox, plan.cover.as_deref(), 120.0, 68.0, 8.0);
        column! {
            if let Some(name) = name {
                container(text(name).caption().muted().no_wrap()).on_press(move |fanbox: &mut Fanbox| {
                    fanbox.open(Route::Creator { id: creator.clone(), tab: CreatorTab::Posts })
                });
            }
            text(plan.title.clone()).label().bold().no_wrap();
            text(tr!("fanbox.plan.fee", fee = i64::from(plan.fee))).caption().color(brand::accent());
            if !plan.description.is_empty() {
                text(plan.description.lines().next().unwrap_or_default().to_owned()).caption().muted().no_wrap();
            }
        }
        .gap(Space::HAIR)
        .grow(1.0)
        .min_width(0.0);
        button(text(tr!("fanbox.plan.manage")))
            .secondary()
            .small()
            .on_press(move |fanbox: &mut Fanbox| fanbox.open_in_browser(url.clone()))
            .tooltip(tr!("fanbox.plan.browser"));
    }
    .gap(Space::NORMAL)
    .align_items(Align::Center)
    .padding(Inset::all(Space::SNUG))
    .fill_width()
    .any()
}
