use std::rc::Rc;
use std::sync::Arc;

use rikka_app::prelude::*;
use rikka_widgets::{column, row};
use twitter_client::{People, ProfileTab, Relation};
use twitter_core::{Mark, Rich, Span, User};

use crate::app::{Confirm, Twitter};
use crate::feeds::{FeedKey, Profile};
use crate::navigation::Route;
use crate::pages::feed::{self, Surroundings};
use crate::pages::header;
use crate::posts::{badge, lock, rich};
use crate::{brand, format, pictures};

const BANNER: f32 = 200.0;
const FACE: f32 = 134.0;
const FACE_RING: f32 = 4.0;
const ROUND: f32 = FACE;

pub(crate) fn view(twitter: &Twitter, handle: &str, tab: ProfileTab) -> Element {
    let user = match twitter.feeds().profile(handle) {
        Some(Profile::Ready(user)) => Arc::clone(user),
        Some(Profile::Failed(error)) => {
            let retry = handle.to_owned();
            return column! {
                header::bar(twitter, format!("@{handle}"), None);
                rule();
                status_page(MaterialSymbol::PERSON_OFF, error.clone())
                    .action(
                        button(text(tr!("twitter.retry")))
                            .secondary()
                            .on_press(move |twitter: &mut Twitter| twitter.retry_profile(retry.clone())),
                    )
                    .fill();
            }
            .fill()
            .any();
        }
        _ => {
            return column! {
                header::bar(twitter, format!("@{handle}"), None);
                rule();
                container(spinner()).center().fill();
            }
            .fill()
            .any();
        }
    };
    let key = FeedKey::Profile {
        user: user.id,
        handle: user.handle.to_lowercase(),
        tab,
    };
    let subtitle = user.counts.posts.map(|posts| {
        tr!(
            "twitter.profile.posts-count",
            count = posts as i64,
            shown = format::count(posts).as_str()
        )
        .to_string()
    });
    let header_user = Arc::clone(&user);
    let lead: Rc<dyn Fn() -> Element> = Rc::new(move || {
        component_with(
            |twitter: &Twitter| twitter,
            Head {
                user: Arc::clone(&header_user),
                tab,
            },
            head,
        )
    });
    let blocked = user.relationship.blocking || user.relationship.blocked_by;
    let private = user.protected
        && !user.relationship.following
        && twitter.me().is_none_or(|me| me.id != user.id);
    let empty = if blocked {
        tr!("twitter.profile.blocked")
    } else if private {
        tr!("twitter.profile.protected")
    } else {
        tr!("twitter.profile.empty")
    };
    let content = feed::body(
        twitter,
        key,
        Surroundings {
            lead: Some(lead),
            empty: Some(empty),
            after: None,
        },
    );
    column! {
        header::bar(twitter, user.name.clone(), subtitle);
        page_stack(tab as usize, content).grow(1.0).fill_width();
    }
    .fill()
    .any()
}

#[derive(Clone, Debug)]
struct Head {
    user: Arc<User>,
    tab: ProfileTab,
}

impl PartialEq for Head {
    fn eq(&self, other: &Head) -> bool {
        Arc::ptr_eq(&self.user, &other.user) && self.tab == other.tab
    }
}

fn head(twitter: &Twitter, head: &Head) -> Element {
    let user = &head.user;
    let mine = twitter.me().is_some_and(|me| me.id == user.id);
    let banner = user
        .banner
        .as_ref()
        .and_then(|banner| pictures::fetched(&format!("{banner}/1500x500")))
        .map(|picture| {
            picture
                .image()
                .fit(ImageFit::Cover)
                .size(Length::FILL, Length::px(BANNER))
                .any()
        })
        .unwrap_or_else(|| {
            container(spacer())
                .background(palette().surface_variant)
                .height(BANNER)
                .fill_width()
                .any()
        });
    let face = container(pictures::face(user, FACE))
        .padding(Inset::all(FACE_RING))
        .background(palette().background)
        .radius(if user.square {
            Corner::Panel.radius()
        } else {
            ROUND
        })
        .position(16.0, BANNER - FACE / 2.0);
    let buttons = row! {
        spacer().grow(1.0);
        if !mine {
            menu(user);
        }
        if !mine && user.can_dm {
            message_button(user);
        }
        relation_button(user, mine);
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .padding(Inset::edges(
        Space::SNUG,
        Space::NORMAL,
        Space::NONE,
        Space::NORMAL,
    ))
    .height(FACE / 2.0 + 16.0)
    .fill_width();
    let info = column! {
        row! {
            text(user.name.clone()).title().bold();
            badge(user, 20.0);
            lock(user, 18.0);
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center);
        row! {
            text(format!("@{}", user.handle)).label().muted();
            if user.relationship.followed_by {
                badge_chip(tr!("twitter.profile.follows-you"));
            }
        }
        .gap(Space::SNUG)
        .align_items(Align::Center);
        if !user.bio.is_empty() {
            rich(&linkified(&user.bio), 15.0, user.id.get());
        }
        details(user);
        if let Some(affiliation) = &user.affiliation {
            row! {
                affiliation.badge.as_ref().and_then(|badge| pictures::fetched(badge)).map(|picture| {
                    picture.image().size(Length::px(18.0), Length::px(18.0))
                });
                text(affiliation.label.clone()).caption().muted();
            }
            .gap(Space::TIGHT)
            .align_items(Align::Center);
        }
        counts(user);
    }
    .gap(Space::SNUG)
    .padding(Inset::xy(Space::NORMAL, Space::SNUG))
    .fill_width();
    let handle = user.handle.clone();
    let tabs = header::tabs(
        head.tab as usize,
        ProfileTab::ALL.iter().map(|tab| tab_label(*tab)),
        move |twitter: &mut Twitter, index: usize| {
            let tab = ProfileTab::ALL
                .get(index)
                .copied()
                .unwrap_or(ProfileTab::Posts);
            twitter.retab(Route::Profile {
                handle: handle.clone(),
                tab,
            });
        },
    );
    column! {
        column_of([banner, face.any()]).fill_width();
        buttons;
        info;
        tabs.strip;
        rule();
    }
    .fill_width()
    .any()
}

fn badge_chip(label: Label) -> Element {
    container(text(label).caption().muted())
        .padding(Inset::xy(Space::TIGHT, Space::HAIR))
        .background(palette().surface_variant)
        .radius(Corner::Control)
        .any()
}

fn linkified(bio: &Rich) -> Rich {
    let text = bio.text().to_owned();
    let mut spans: Vec<Span> = Vec::new();
    let mut offset = 0;
    for word in text.split_inclusive(char::is_whitespace) {
        let trimmed = word.trim_end();
        let start = offset;
        offset += word.len();
        let clean = trimmed.trim_end_matches(['.', ',', '!', '?', ')', ':']);
        if clean.len() < 2 {
            continue;
        }
        let mark = if let Some(handle) = clean.strip_prefix('@') {
            handle
                .chars()
                .all(|character| character.is_ascii_alphanumeric() || character == '_')
                .then(|| Mark::Mention {
                    handle: handle.to_owned(),
                    user: None,
                })
        } else if let Some(tag) = clean.strip_prefix('#') {
            Some(Mark::Hashtag(tag.to_owned()))
        } else if clean.starts_with("https://") || clean.starts_with("http://") {
            Some(Mark::Link {
                url: clean.to_owned(),
                display: clean.to_owned(),
            })
        } else {
            None
        };
        if let Some(mark) = mark {
            spans.push(Span {
                range: start..start + clean.len(),
                mark,
            });
        }
    }
    Rich::new(text, spans)
}

fn details(user: &User) -> Option<Element> {
    let mut pieces: Vec<Element> = Vec::new();
    if !user.location.is_empty() {
        pieces.push(detail(
            MaterialSymbol::LOCATION_ON,
            user.location.clone(),
            None,
        ));
    }
    if let Some(website) = &user.website {
        pieces.push(detail(
            MaterialSymbol::LINK,
            website.display.clone(),
            Some(website.url.clone()),
        ));
    }
    if let Some(joined) = user.joined_at {
        pieces.push(detail(
            MaterialSymbol::CALENDAR_MONTH,
            tr!(
                "twitter.profile.joined",
                date = format::month_year(joined).as_str()
            )
            .to_string(),
            None,
        ));
    }
    (!pieces.is_empty()).then(|| {
        row_of(pieces)
            .gap(Space::NORMAL)
            .wrap_items()
            .fill_width()
            .any()
    })
}

fn detail(symbol: MaterialSymbol, caption: String, url: Option<String>) -> Element {
    let colored = url.is_some();
    let body = row! {
        icon(symbol).extent(Length::px(18.0)).color(palette().text_muted);
        text(caption).label().color(if colored { brand::accent() } else { palette().text_muted }).no_wrap();
    }
    .gap(Space::HAIR)
    .align_items(Align::Center);
    match url {
        Some(url) => container(body)
            .on_press(move |twitter: &mut Twitter| twitter.follow_url(url.clone()))
            .any(),
        None => body.any(),
    }
}

fn counts(user: &User) -> Element {
    let link = |count: Option<u64>, label: Label, kind: People| {
        let handle = user.handle.clone();
        container(
            row! {
                text(count.map(format::count).unwrap_or_default()).label().bold().tabular();
                text(label).label().muted();
            }
            .gap(Space::TIGHT),
        )
        .on_press(move |twitter: &mut Twitter| {
            twitter.open(Route::People {
                handle: handle.clone(),
                kind,
            });
        })
    };
    row! {
        link(user.counts.following, tr!("twitter.profile.following"), People::Following);
        link(user.counts.followers, tr!("twitter.profile.followers"), People::Followers);
    }
    .gap(Space::LOOSE)
    .any()
}

fn tab_label(tab: ProfileTab) -> Label {
    match tab {
        ProfileTab::Posts => tr!("twitter.profile.tab.posts"),
        ProfileTab::Replies => tr!("twitter.profile.tab.replies"),
        ProfileTab::Photos => tr!("twitter.profile.tab.photos"),
        ProfileTab::Videos => tr!("twitter.profile.tab.videos"),
        ProfileTab::Likes => tr!("twitter.profile.tab.likes"),
    }
}

fn message_button(user: &Arc<User>) -> Element {
    let user = Arc::clone(user);
    button(icon(MaterialSymbol::MAIL).extent(Length::px(20.0)))
        .secondary()
        .icon_only()
        .on_press(move |twitter: &mut Twitter| twitter.message_user(Arc::clone(&user)))
        .tooltip(tr!("twitter.chats.message"))
        .any()
}

pub(crate) fn relation_button(user: &Arc<User>, mine: bool) -> Element {
    if mine {
        return button(text(tr!("twitter.profile.edit")).label().bold())
            .secondary()
            .on_press(|twitter: &mut Twitter| {
                twitter.follow_url("https://x.com/settings/profile".to_owned());
            })
            .any();
    }
    let relationship = user.relationship;
    let user = Arc::clone(user);
    if relationship.blocking {
        return button(text(tr!("twitter.profile.blocked-button")).label().bold())
            .danger()
            .on_press(move |twitter: &mut Twitter| twitter.relate(&user, Relation::Unblock))
            .tooltip(tr!("twitter.profile.unblock"))
            .any();
    }
    let (label, primary) = if relationship.following {
        (tr!("twitter.profile.following-button"), false)
    } else if relationship.follow_requested {
        (tr!("twitter.profile.pending"), false)
    } else if relationship.followed_by {
        (tr!("twitter.profile.follow-back"), true)
    } else {
        (tr!("twitter.profile.follow"), true)
    };
    let pressed = button(text(label).label().bold())
        .on_press(move |twitter: &mut Twitter| twitter.follow(&user));
    match primary {
        true => pressed.primary().any(),
        false => pressed.secondary().any(),
    }
}

fn menu(user: &Arc<User>) -> Element {
    let user = Arc::clone(user);
    menu_button(
        icon(MaterialSymbol::MORE_HORIZ).extent(Length::px(20.0)),
        move || {
            let muting = user.relationship.muting;
            let blocking = user.relationship.blocking;
            let handle = user.handle.clone();
            let muted = Arc::clone(&user);
            let blocked = Arc::clone(&user);
            let listed = Arc::clone(&user);
            vec![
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
                menu_item(if blocking {
                    tr!("twitter.profile.unblock-handle", handle = handle.as_str())
                } else {
                    tr!("twitter.profile.block-handle", handle = handle.as_str())
                })
                .icon(MaterialSymbol::BLOCK)
                .on_press(move |twitter: &mut Twitter| {
                    if blocking {
                        twitter.relate(&blocked, Relation::Unblock);
                    } else {
                        twitter.ask(Confirm::Block(Arc::clone(&blocked)));
                    }
                }),
                menu_item(tr!("twitter.profile.lists-of", handle = handle.as_str()))
                    .icon(MaterialSymbol::LIST_ALT)
                    .on_press(move |twitter: &mut Twitter| {
                        twitter.open_user_lists(listed.handle.clone())
                    }),
                menu_item(tr!("twitter.post.copy-link"))
                    .icon(MaterialSymbol::LINK)
                    .on_press({
                        let url = user.profile_url();
                        move |twitter: &mut Twitter| {
                            rikka_ui::clipboard::set_text(&url);
                            twitter.show_toast(tr!("twitter.toast.copied").to_string());
                        }
                    }),
            ]
        },
    )
    .secondary()
    .icon_only()
    .indicator(false)
    .any()
}
