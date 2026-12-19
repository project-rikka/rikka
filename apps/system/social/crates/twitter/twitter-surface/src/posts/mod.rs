mod card;
mod focal;
mod media;
mod quote;
mod text;

use std::sync::Arc;

use rikka_app::prelude::*;
use rikka_widgets::{column, row};
use twitter_client::{Engagers, Relation};
use twitter_core::{Context, Post, Tweet, User, Verification};

use crate::app::{Confirm, Twitter};
use crate::navigation::Route;
use crate::{brand, format, pictures};

pub(crate) use focal::focal;
pub(crate) use text::rich;

pub(crate) const FACE: f32 = 40.0;
pub(crate) const BODY_TEXT: f32 = 15.0;
const CONTENT: f32 = 600.0 - 16.0 * 2.0 - FACE - 12.0;
const JOINT: f32 = 2.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Joints {
    pub(crate) above: bool,
    pub(crate) below: bool,
    pub(crate) rule: bool,
}

#[derive(Clone, Debug)]
struct Props {
    post: Post,
    joints: Joints,
}

impl PartialEq for Props {
    fn eq(&self, other: &Props) -> bool {
        self.joints == other.joints
            && Arc::ptr_eq(&self.post.tweet, &other.post.tweet)
            && self.post.context == other.post.context
    }
}

pub(crate) fn row(post: &Post, joints: Joints) -> Element {
    component_with(
        |twitter: &Twitter| twitter,
        Props {
            post: post.clone(),
            joints: Joints {
                rule: joints.rule || !joints.below,
                ..joints
            },
        },
        row_view,
    )
}

fn row_view(twitter: &Twitter, props: &Props) -> Element {
    let post = &props.post;
    let tweet = &post.tweet;
    let joints = props.joints;
    let context = post.context.as_ref().map(context_line);
    let avatar_column = column! {
        if joints.above {
            joint(Space::TIGHT.px());
        } else {
            spacer().height(Space::TIGHT.px());
        }
        avatar_button(&tweet.author);
        if joints.below {
            joint(0.0).grow(1.0);
        }
    }
    .align_items(Align::Center)
    .width(FACE)
    .fill_height();
    let body = column! {
        head(twitter, tweet);
        reply_line(tweet);
        content(twitter, tweet, CONTENT);
        actions(twitter, tweet, false);
    }
    .gap(Space::TIGHT)
    .padding(Inset::edges(
        Space::TIGHT,
        Space::NONE,
        Space::SNUG,
        Space::NONE,
    ))
    .grow(1.0);
    let id = tweet.id;
    let cell = container(
        column! {
            context;
            row! {
                avatar_column;
                body;
            }
            .gap(Space::SNUG)
            .fill_width();
        }
        .padding(Inset::xy(Space::NORMAL, Space::NONE))
        .fill_width(),
    )
    .on_press(move |twitter: &mut Twitter| twitter.open_tweet(id))
    .fill_width();
    match joints.rule {
        true => column_of([cell.any(), rule().any()]).fill_width().any(),
        false => cell.any(),
    }
}

fn joint(height: f32) -> Element {
    container(spacer())
        .width(JOINT)
        .height(height)
        .background(palette().outline)
        .any()
}

fn context_line(context: &Context) -> Element {
    let (symbol, caption, handle) = match context {
        Context::Reposted(user) => (
            MaterialSymbol::REPEAT,
            tr!("twitter.post.reposted", name = user.name.as_str()).to_string(),
            Some(user.handle.clone()),
        ),
        Context::Pinned => (
            MaterialSymbol::PUSH_PIN,
            tr!("twitter.post.pinned").to_string(),
            None,
        ),
        Context::Social(caption) => (MaterialSymbol::FAVORITE, caption.clone(), None),
    };
    let line = row! {
        container(icon(symbol).extent(Length::px(16.0)).color(palette().text_muted))
            .align_x(Align::End)
            .width(FACE);
        text(caption).caption().bold().muted().no_wrap();
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .padding(Inset::edges(
        Space::TIGHT,
        Space::NONE,
        Space::NONE,
        Space::NONE,
    ));
    match handle {
        Some(handle) => container(line)
            .on_press(move |twitter: &mut Twitter| twitter.open_profile(handle.clone()))
            .any(),
        None => line.any(),
    }
}

pub(crate) fn avatar_button(user: &Arc<User>) -> Element {
    let handle = user.handle.clone();
    container(pictures::face(user, FACE))
        .focusless()
        .on_press(move |twitter: &mut Twitter| twitter.open_profile(handle.clone()))
        .any()
}

pub(crate) fn lock(user: &User, side: f32) -> Option<Element> {
    user.protected.then(|| {
        icon(MaterialSymbol::LOCK)
            .extent(Length::px(side))
            .color(palette().text)
            .any()
    })
}

pub(crate) fn badge(user: &User, side: f32) -> Option<Element> {
    let color = match user.verification {
        Verification::None => return None,
        Verification::Blue => brand::accent(),
        Verification::Business => brand::gold(),
        Verification::Government => brand::government(),
    };
    Some(
        icon(MaterialSymbol::VERIFIED)
            .extent(Length::px(side))
            .color(color)
            .tooltip(tr!("twitter.profile.verified"))
            .any(),
    )
}

fn head(twitter: &Twitter, tweet: &Arc<Tweet>) -> Element {
    let author = &tweet.author;
    let handle = author.handle.clone();
    row! {
        container(
            row! {
                text(author.name.clone()).label().bold().no_wrap().shrink(1.0);
                badge(author, 18.0);
                lock(author, 14.0);
                text(format!("@{}", author.handle)).label().muted().no_wrap().shrink(1.0);
                text("·").label().muted();
                text(format::since(tweet.created_at))
                    .label()
                    .muted()
                    .no_wrap()
                    .tooltip(format::moment(tweet.created_at));
            }
            .gap(Space::TIGHT)
            .align_items(Align::Center),
        )
        .on_press(move |twitter: &mut Twitter| twitter.open_profile(handle.clone()))
        .shrink(1.0);
        spacer().grow(1.0);
        more_menu(twitter, tweet);
    }
    .align_items(Align::Center)
    .fill_width()
    .any()
}

fn reply_line(tweet: &Tweet) -> Option<Element> {
    let reply = tweet.reply_to.as_ref()?;
    if reply.handle.is_empty() || reply.user == Some(tweet.author.id) {
        return None;
    }
    let handle = reply.handle.clone();
    Some(
        row! {
            text(tr!("twitter.post.replying-to")).label().muted();
            container(text(format!("@{}", reply.handle)).label().color(brand::accent()))
                .on_press(move |twitter: &mut Twitter| twitter.open_profile(handle.clone()));
        }
        .gap(Space::TIGHT)
        .any(),
    )
}

pub(crate) fn content(twitter: &Twitter, tweet: &Arc<Tweet>, width: f32) -> Element {
    column! {
        if let Some(notice) = &tweet.notice {
            container(text(notice.clone()).caption().muted())
                .padding(Inset::all(Space::SNUG))
                .background(palette().surface_variant)
                .radius(Corner::Control)
                .fill_width();
        }
        if !tweet.text.is_empty() {
            text::post(twitter, tweet, BODY_TEXT);
        }
        media::grid(twitter, tweet, width);
        card::card(tweet, width);
        tweet.quoted.as_ref().map(|quoted| quote::quoted(twitter, quoted, width));
        if let Some(note) = &tweet.note {
            community_note(note);
        }
    }
    .gap(Space::SNUG)
    .fill_width()
    .any()
}

fn community_note(note: &twitter_core::Rich) -> Element {
    brand::outlined(
        column! {
            row! {
                icon(MaterialSymbol::GROUPS).extent(Length::px(18.0)).color(palette().text);
                text(tr!("twitter.post.community-note")).label().bold();
            }
            .gap(Space::TIGHT)
            .align_items(Align::Center);
            rich(note, 14.0, 0);
        }
        .gap(Space::TIGHT)
        .fill_width(),
    )
    .fill_width()
    .any()
}

fn stat<Marker>(
    symbol: MaterialSymbol,
    count: Option<u64>,
    active: Option<Color>,
    label: Label,
    press: impl IntoHandler<(), (), Marker>,
) -> Element {
    let color = active.unwrap_or(palette().text_muted);
    button(stat_face(symbol, count, color))
        .ghost()
        .small()
        .on_press(press)
        .tooltip(label)
        .any()
}

fn stat_face(symbol: MaterialSymbol, count: Option<u64>, color: Color) -> impl View {
    row! {
        icon(symbol).extent(Length::px(18.0)).color(color);
        if let Some(count) = count.filter(|count| *count > 0) {
            text(format::count(count))
                .caption()
                .color(color)
                .tabular()
                .odometer(Counting::Value(count as f64));
        }
    }
    .gap(Space::TIGHT)
    .align_items(Align::Center)
}

pub(crate) fn actions(twitter: &Twitter, tweet: &Arc<Tweet>, focal: bool) -> Element {
    let counts = tweet.counts;
    let engaged = tweet.engagement;
    let id = tweet.id;
    let replying = Arc::clone(tweet);
    let quoting = Arc::clone(tweet);
    let shared = Arc::clone(tweet);
    let shown = |count: u64| (!focal).then_some(count);
    let shareable = tweet.can_repost(twitter.me().map(|me| me.id));
    let reposts = shown(counts.reposts + counts.quotes);
    let repost_color = match engaged.reposted {
        true => brand::repost(),
        false => palette().text_muted,
    };
    let repost_menu = if !shareable && !engaged.reposted {
        let face = stat_face(
            MaterialSymbol::REPEAT,
            reposts,
            theme().disabled(repost_color),
        );
        container(button(face).ghost().small().enabled(false))
            .on_press(|_twitter: &mut Twitter| skip_view())
            .tooltip(tr!("twitter.post.protected"))
            .any()
    } else {
        menu_button(
            stat_face(MaterialSymbol::REPEAT, reposts, repost_color),
            move || {
                vec![
                    menu_item(if engaged.reposted {
                        tr!("twitter.post.undo-repost")
                    } else {
                        tr!("twitter.post.repost")
                    })
                    .icon(MaterialSymbol::REPEAT)
                    .on_press(move |twitter: &mut Twitter| twitter.repost(id, !engaged.reposted)),
                    menu_item(tr!("twitter.post.quote"))
                        .icon(MaterialSymbol::EDIT)
                        .enabled(shareable)
                        .on_press({
                            let quoting = Arc::clone(&quoting);
                            move |twitter: &mut Twitter| twitter.quote(Arc::clone(&quoting))
                        }),
                ]
            },
        )
        .ghost()
        .small()
        .indicator(false)
        .tooltip(tr!("twitter.post.repost"))
        .any()
    };
    let mut items = vec![
        stat(
            MaterialSymbol::CHAT_BUBBLE,
            shown(counts.replies),
            None,
            tr!("twitter.post.reply"),
            move |twitter: &mut Twitter| twitter.reply(Arc::clone(&replying)),
        ),
        repost_menu,
        stat(
            MaterialSymbol::FAVORITE,
            shown(counts.likes),
            engaged.liked.then(brand::like),
            if engaged.liked {
                tr!("twitter.post.unlike")
            } else {
                tr!("twitter.post.like")
            },
            move |twitter: &mut Twitter| twitter.like(id, !engaged.liked),
        ),
    ];
    if !focal {
        items.push(stat(
            MaterialSymbol::BAR_CHART,
            counts.views,
            None,
            tr!("twitter.post.views"),
            move |twitter: &mut Twitter| twitter.open_tweet(id),
        ));
    }
    items.push(stat(
        MaterialSymbol::BOOKMARK,
        shown(counts.bookmarks).filter(|_| focal),
        engaged.bookmarked.then(brand::accent),
        if engaged.bookmarked {
            tr!("twitter.post.unbookmark")
        } else {
            tr!("twitter.post.bookmark")
        },
        move |twitter: &mut Twitter| twitter.bookmark(id, !engaged.bookmarked),
    ));
    items.push(stat(
        MaterialSymbol::LINK,
        None,
        None,
        tr!("twitter.post.copy-link"),
        move |twitter: &mut Twitter| twitter.copy_link(&shared),
    ));
    row_of(
        items
            .into_iter()
            .map(|item| container(item).grow(1.0).any()),
    )
    .align_items(Align::Center)
    .fill_width()
    .any()
}

fn more_menu(twitter: &Twitter, tweet: &Arc<Tweet>) -> Element {
    let mine = twitter.me().is_some_and(|me| me.id == tweet.author.id);
    let pinned = twitter.me().is_some_and(|me| me.pinned.contains(&tweet.id));
    let tweet = Arc::clone(tweet);
    menu_button(
        icon(MaterialSymbol::MORE_HORIZ)
            .extent(Length::px(18.0))
            .color(palette().text_muted),
        move || {
            let id = tweet.id;
            let author = Arc::clone(&tweet.author);
            let url = tweet.url();
            let mut items = Vec::new();
            if mine {
                items.push(
                    menu_item(tr!("twitter.post.delete"))
                        .icon(MaterialSymbol::DELETE)
                        .on_press(move |twitter: &mut Twitter| twitter.ask(Confirm::Delete(id))),
                );
                items.push(
                    menu_item(if pinned {
                        tr!("twitter.post.unpin")
                    } else {
                        tr!("twitter.post.pin")
                    })
                    .icon(MaterialSymbol::PUSH_PIN)
                    .on_press(move |twitter: &mut Twitter| twitter.pin(id, !pinned)),
                );
            } else {
                let following = author.relationship.following;
                let muting = author.relationship.muting;
                let handle = author.handle.clone();
                let followed = Arc::clone(&author);
                let muted = Arc::clone(&author);
                let blocked = Arc::clone(&author);
                items.push(
                    menu_item(if following {
                        tr!("twitter.profile.unfollow-handle", handle = handle.as_str())
                    } else {
                        tr!("twitter.profile.follow-handle", handle = handle.as_str())
                    })
                    .icon(if following {
                        MaterialSymbol::PERSON_REMOVE
                    } else {
                        MaterialSymbol::PERSON_ADD
                    })
                    .on_press(move |twitter: &mut Twitter| twitter.follow(&followed)),
                );
                items.push(
                    menu_item(if muting {
                        tr!("twitter.profile.unmute-handle", handle = handle.as_str())
                    } else {
                        tr!("twitter.profile.mute-handle", handle = handle.as_str())
                    })
                    .icon(MaterialSymbol::VOLUME_OFF)
                    .on_press(move |twitter: &mut Twitter| {
                        twitter.relate(
                            &muted,
                            if muting {
                                Relation::Unmute
                            } else {
                                Relation::Mute
                            },
                        );
                    }),
                );
                items.push(
                    menu_item(tr!(
                        "twitter.profile.block-handle",
                        handle = handle.as_str()
                    ))
                    .icon(MaterialSymbol::BLOCK)
                    .on_press(move |twitter: &mut Twitter| {
                        twitter.ask(Confirm::Block(Arc::clone(&blocked)))
                    }),
                );
            }
            items.push(menu_separator());
            items.push(
                menu_item(tr!("twitter.post.liked-by"))
                    .icon(MaterialSymbol::FAVORITE)
                    .on_press(move |twitter: &mut Twitter| {
                        twitter.open(Route::Engagers {
                            tweet: id,
                            kind: Engagers::Likes,
                        });
                    }),
            );
            items.push(
                menu_item(tr!("twitter.post.reposted-by"))
                    .icon(MaterialSymbol::REPEAT)
                    .on_press(move |twitter: &mut Twitter| {
                        twitter.open(Route::Engagers {
                            tweet: id,
                            kind: Engagers::Reposts,
                        });
                    }),
            );
            for (index, media) in tweet.media.iter().enumerate() {
                let media = media.clone();
                items.push(
                    menu_item(tr!(
                        "twitter.media.save-numbered",
                        number = (index + 1) as i64
                    ))
                    .icon(MaterialSymbol::DOWNLOAD)
                    .on_press(move |twitter: &mut Twitter| twitter.save_media(media.clone())),
                );
            }
            items.push(
                menu_item(tr!("twitter.post.open-in-browser"))
                    .icon(MaterialSymbol::OPEN_IN_NEW)
                    .on_press(move |twitter: &mut Twitter| twitter.follow_url(url.clone())),
            );
            items
        },
    )
    .ghost()
    .icon_only()
    .small()
    .indicator(false)
    .align_end()
    .any()
}
