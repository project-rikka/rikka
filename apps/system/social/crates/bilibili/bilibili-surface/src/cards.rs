use bilibili_api::{LiveRoom, Mid, SpaceOrder, UserCard, Video};
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::hub::Bili;
use crate::nav::{Route, UserTab};
use crate::{brand, pictures, wording};

pub(crate) const CAPTION: f32 = 76.0;
const LABEL_LINE: f32 = 20.0;
const FACE: f32 = 40.0;

pub(crate) fn clamp(content: Text, lines: f32, line: f32) -> Element {
    container(content)
        .max_height(Length::px(lines * line))
        .clip_content()
        .any()
}

fn overlay_badge(label: String, tint: Color) -> Element {
    container(
        text(label)
            .caption()
            .semibold()
            .no_wrap()
            .color(Color::WHITE),
    )
    .padding(Inset::xy(Space::TIGHT, Space::HAIR))
    .radius(Corner::Detail)
    .background(tint)
    .any()
}

pub(crate) fn thumbnail(video: &Video, width: f32) -> Element {
    let height = width * 9.0 / 16.0;
    let radius = (width / 28.0).clamp(6.0, 10.0);
    let mut layers = vec![pictures::framed(&video.cover, width, height, radius)];
    let mut stats = Vec::new();
    if video.stat.views > 0 {
        stats.push(
            row! {
                icon(MaterialSymbol::PLAY_CIRCLE).extent(Length::px(14.0)).color(Color::WHITE);
                text(wording::count(video.stat.views)).caption().color(Color::WHITE).no_wrap();
            }
            .gap(Space::HAIR)
            .align_items(Align::Center)
            .any(),
        );
    }
    if video.stat.danmaku > 0 {
        stats.push(
            row! {
                icon(MaterialSymbol::SUBTITLES).extent(Length::px(14.0)).color(Color::WHITE);
                text(wording::count(video.stat.danmaku)).caption().color(Color::WHITE).no_wrap();
            }
            .gap(Space::HAIR)
            .align_items(Align::Center)
            .any(),
        );
    }
    layers.push(
        container(
            row! {
                row_of(stats).gap(Space::SNUG).align_items(Align::Center);
                spacer().grow(1.0);
                if !video.duration.is_zero() {
                    text(wording::length(video.duration)).caption().semibold().color(Color::WHITE).no_wrap().tabular();
                }
            }
            .align_items(Align::Center)
            .padding(Inset::xy(Space::SNUG, Space::TIGHT))
            .fill_width(),
        )
        .background_gradient(rikka_types::Gradient::linear(std::f32::consts::PI, Color::TRANSPARENT, Color::BLACK.with_alpha(0.6)))
        .align_y(Align::End)
        .size(Length::px(width), Length::px(height))
        .position(0.0, 0.0)
        .any(),
    );
    if let Some(progress) = video.progress.filter(|_| !video.duration.is_zero()) {
        let share = (progress.as_secs_f32() / video.duration.as_secs_f32()).clamp(0.0, 1.0);
        layers.push(
            container(
                container(spacer())
                    .background(brand::accent())
                    .size(Length::px(width * share), Length::px(3.0)),
            )
            .background(Color::WHITE.with_alpha(0.4))
            .size(Length::px(width), Length::px(3.0))
            .position(0.0, height - 3.0)
            .any(),
        );
    }
    container(column_of(layers).size(Length::px(width), Length::px(height)))
        .radius(radius)
        .clip_content()
        .any()
}

pub(crate) fn owner_link(name: String, mid: Mid) -> Element {
    let label = row! {
        icon(MaterialSymbol::PERSON).extent(Length::px(14.0)).color(palette().text_muted);
        text(name).caption().muted().no_wrap().shrink(1.0).min_width(0.0);
    }
    .gap(Space::HAIR)
    .align_items(Align::Center);
    match mid.get() {
        0 => label.any(),
        _ => container(label)
            .on_press(move |bili: &mut Bili| bili.open_user(mid))
            .any(),
    }
}

pub(crate) fn video_tile(video: &Video, width: f32) -> Element {
    let watched = video.clone();
    let reason = video.reason.clone();
    let body = column! {
        thumbnail(video, width);
        clamp(text(video.title.clone()).label().semibold(), 2.0, LABEL_LINE);
        if let Some(reason) = reason {
            container(text(reason).caption().color(brand::accent()).no_wrap())
                .padding(Inset::xy(Space::TIGHT, Space::NONE))
                .radius(Corner::Detail)
                .background(brand::accent().with_alpha(0.12));
        }
        row! {
            owner_link(video.owner.name.clone(), video.owner.mid).shrink(1.0).min_width(0.0);
            if let Some(published) = video.published {
                text(format!("· {}", wording::since(published))).caption().muted().no_wrap();
            }
        }
        .gap(Space::HAIR)
        .align_items(Align::Center);
    }
    .gap(Space::TIGHT)
    .width(width);
    container(body)
        .radius(Corner::Panel)
        .on_press(move |bili: &mut Bili| bili.watch(&watched))
        .any()
}

pub(crate) fn video_row(video: &Video, thumb: f32, rank: Option<usize>) -> Element {
    let watched = video.clone();
    let rank = rank.map(|rank| {
        text(rank.to_string())
            .title()
            .bold()
            .color(match rank {
                1..=3 => brand::accent(),
                _ => palette().text_muted,
            })
            .tabular()
            .width(36.0)
    });
    container(
        row! {
            rank;
            thumbnail(video, thumb);
            column! {
                clamp(text(video.title.clone()).label().semibold(), 2.0, LABEL_LINE);
                owner_link(video.owner.name.clone(), video.owner.mid);
                text(wording::byline(video.stat.views, video.published)).caption().muted().no_wrap();
                if let Some(at) = video.watched_at {
                    text(tr!("bilibili.history.watched", when = wording::since(at).as_str())).caption().muted().no_wrap();
                }
            }
            .gap(Space::TIGHT)
            .grow(1.0)
            .min_width(0.0);
        }
        .gap(Space::NORMAL)
        .align_items(Align::Start)
        .fill_width(),
    )
    .radius(Corner::Panel)
    .on_press(move |bili: &mut Bili| bili.watch(&watched))
    .fill_width()
    .any()
}

pub(crate) fn follow_button(bili: &Bili, mid: Mid, known: bool) -> Element {
    if bili.me_id() == Some(mid) {
        return Element::empty();
    }
    let following = bili.is_following(mid, known);
    let face = button(text(match following {
        true => tr!("bilibili.user.following"),
        false => tr!("bilibili.user.follow"),
    }));
    let face = match following {
        true => face.secondary(),
        false => face.primary(),
    };
    motion::swap(
        following,
        face.small()
            .on_press(move |bili: &mut Bili| bili.follow_user(mid, !following)),
    )
}

pub(crate) fn user_row(bili: &Bili, user: &UserCard) -> Element {
    let mid = user.owner.mid;
    let detail = [
        (user.fans > 0).then(|| {
            tr!(
                "bilibili.user.fans",
                count = wording::count(user.fans).as_str()
            )
            .to_string()
        }),
        (user.videos > 0).then(|| {
            tr!(
                "bilibili.user.videos",
                count = wording::count(user.videos).as_str()
            )
            .to_string()
        }),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ");
    container(
        row! {
            pictures::face(&user.owner.face, &user.owner.name, FACE);
            column! {
                row! {
                    text(user.owner.name.clone()).label().semibold().no_wrap();
                    if user.level > 0 {
                        text(format!("Lv{}", user.level)).caption().color(brand::accent());
                    }
                }
                .gap(Space::TIGHT)
                .align_items(Align::Center);
                if let Some(verified) = user.verified.clone() {
                    text(verified).caption().color(brand::link()).no_wrap();
                }
                if !detail.is_empty() {
                    text(detail).caption().muted().no_wrap();
                }
                if !user.sign.is_empty() {
                    text(user.sign.clone()).caption().muted().no_wrap();
                }
            }
            .gap(Space::HAIR)
            .grow(1.0)
            .min_width(0.0);
            follow_button(bili, mid, user.following);
        }
        .gap(Space::NORMAL)
        .align_items(Align::Center)
        .fill_width(),
    )
    .radius(Corner::Panel)
    .on_press(move |bili: &mut Bili| bili.open_user(mid))
    .fill_width()
    .any()
}

pub(crate) fn live_tile(room: &LiveRoom, width: f32) -> Element {
    let height = width * 9.0 / 16.0;
    let id = room.room;
    let mut layers = vec![pictures::framed(&room.cover, width, height, 8.0)];
    layers.push(
        container(
            row! {
                if room.live {
                    overlay_badge(tr!("bilibili.live.badge").to_string(), brand::accent());
                }
                spacer().grow(1.0);
                if !room.audience.is_empty() {
                    overlay_badge(room.audience.clone(), Color::BLACK.with_alpha(0.7));
                }
            }
            .padding(Inset::all(Space::TIGHT))
            .fill_width(),
        )
        .size(Length::px(width), Length::px(height))
        .position(0.0, 0.0)
        .any(),
    );
    container(
        column! {
            container(column_of(layers).size(Length::px(width), Length::px(height))).radius(8.0).clip_content();
            row! {
                pictures::face(&room.anchor.face, &room.anchor.name, 28.0);
                column! {
                    clamp(text(room.title.clone()).label().semibold(), 1.0, LABEL_LINE);
                    text(match room.area.is_empty() {
                        true => room.anchor.name.clone(),
                        false => format!("{} · {}", room.anchor.name, room.area),
                    })
                    .caption()
                    .muted()
                    .no_wrap();
                }
                .grow(1.0)
                .min_width(0.0);
            }
            .gap(Space::SNUG)
            .align_items(Align::Center);
        }
        .gap(Space::TIGHT)
        .width(width),
    )
    .radius(Corner::Panel)
    .on_press(move |bili: &mut Bili| bili.go(Route::Room(id)))
    .any()
}

impl Bili {
    pub(crate) fn open_user(&mut self, mid: Mid) {
        self.go(Route::User {
            mid,
            tab: UserTab::Videos(SpaceOrder::Newest),
        });
    }
}
