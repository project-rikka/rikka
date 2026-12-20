use rikka_app::prelude::*;
use rikka_format::format_duration;
use rikka_widgets::{column, row};
use youtube_api::{Chapter, Entry, Item, Owner, PlaylistId, Rating, Video, VideoId, Watch};

use crate::cards::{ROW_THUMB, lit, video_row};
use crate::comments;
use crate::controls::{Stage, surface};
use crate::feeds::{FeedKey, Status};
use crate::nav::Place;
use crate::pictures::{framed, round};
use crate::translation;
use crate::tube::{Details, Tube};

const RELATED: f32 = 402.0;
const GUTTER: f32 = 24.0;
const THEATER_SHARE: f32 = 0.78;
const LEAST_MAIN: f32 = 480.0;
const DESCRIBED_LINES: f32 = 3.0;
const DESCRIPTION_LINE: f32 = 20.0;
const CHAPTER_THUMB: f32 = 120.0;

pub(crate) fn view(tube: &Tube, video: &VideoId, playlist: Option<&PlaylistId>) -> Element {
    let watch = tube.watch_of(video).cloned();
    let width = tube.here().size.width;
    let height = tube.here().size.height;
    let side = width >= LEAST_MAIN + RELATED + GUTTER * 3.0;
    let theater = tube.preferences.theater() || !side;
    let related = related(tube, video, watch.as_deref(), playlist.is_some());
    let page = match (theater, side) {
        (true, true) => column! {
            container(surface(tube, Stage::Page)).height(theater_height(width, height)).fill_width();
            row! {
                main(tube, video, watch.as_deref(), None).grow(1.0).min_width(0.0);
                related.width(RELATED);
            }
            .gap(GUTTER)
            .align_items(Align::Start)
            .padding(Inset::xy(GUTTER, Space::NONE))
            .fill_width();
        }
        .gap(Space::NORMAL)
        .fill_width()
        .any(),
        (true, false) => column! {
            container(surface(tube, Stage::Page)).height(theater_height(width, height)).fill_width();
            main(tube, video, watch.as_deref(), Some(related))
                .padding(Inset::xy(GUTTER, Space::NONE));
        }
        .gap(Space::NORMAL)
        .fill_width()
        .any(),
        (false, _) => {
            let main_width = width - RELATED - GUTTER * 3.0;
            row! {
                column! {
                    container(surface(tube, Stage::Page))
                        .size(Length::px(main_width), Length::px(main_width * 9.0 / 16.0))
                        .radius(Corner::Panel)
                        .clip_content();
                    main(tube, video, watch.as_deref(), None);
                }
                .gap(Space::NORMAL)
                .width(main_width);
                related.width(RELATED);
            }
            .gap(GUTTER)
            .align_items(Align::Start)
            .padding(Inset::edges(Space::LOOSE, GUTTER, Space::NONE, GUTTER))
            .fill_width()
            .any()
        }
    };
    let related_key = FeedKey::Related(video.clone());
    scrollable(page)
        .place(&tube.here().page_place)
        .shows(video.clone())
        .on_approach_end(move |tube: &mut Tube| tube.approach_watch_end(&related_key))
        .fill()
        .any()
}

fn theater_height(width: f32, height: f32) -> f32 {
    (width * 9.0 / 16.0).min(height * THEATER_SHARE)
}

fn main(tube: &Tube, video: &VideoId, watch: Option<&Watch>, extra: Option<Element>) -> Flex {
    let mut parts = Vec::new();
    match (tube.details.get(video), watch) {
        (_, Some(watch)) => parts.extend(about(tube, video, watch)),
        (Some(Details::Failed(reason)), None) => {
            parts.push(status_page(MaterialSymbol::ERROR, reason.clone()).any());
        }
        _ => parts.push(
            container(spinner())
                .center()
                .padding(Inset::all(Space::WIDE))
                .fill_width()
                .any(),
        ),
    }
    parts.extend(extra);
    if let Some(discussion) = tube
        .here()
        .discussion
        .as_ref()
        .filter(|discussion| &discussion.video == video && watch.is_some())
    {
        parts.push(comments::header(discussion));
        parts.extend(discussion.threads.iter().map(|thread| {
            comments::thread(&tube.translations, discussion, thread)
                .keyed(thread.comment.id.clone())
                .transition(motion::fade())
        }));
        parts.extend(comments::status(discussion));
    }
    column_of(parts)
        .gap(Space::NORMAL)
        .padding(Inset::edges(
            Space::NONE,
            Space::NONE,
            Space::WIDE,
            Space::NONE,
        ))
        .fill_width()
}

fn about(tube: &Tube, video: &VideoId, watch: &Watch) -> [Element; 3] {
    let rating = tube.rating_of(video);
    let subscribed = watch
        .owner
        .as_ref()
        .and_then(|owner| {
            let id = owner.channel.id.as_ref()?;
            Some(tube.subscribed_to(id, owner.subscribed))
        })
        .unwrap_or(false);
    let downloading = crate::downloads::has(&tube.downloads, video);
    [
        text(watch.title.clone()).text_size(20.0).bold().any(),
        owner_row(watch, rating, subscribed, downloading),
        description(tube, watch, tube.here().description_open),
    ]
}

fn owner_row(watch: &Watch, rating: Rating, subscribed: bool, downloading: bool) -> Element {
    let video = watch.id.clone();
    let liked = video.clone();
    let disliked = video.clone();
    let shared = video.watch_url();
    let saved = Video {
        title: watch.title.clone(),
        channel: watch.owner.as_ref().map(|owner| owner.channel.clone()),
        ..Video::bare(video.clone(), youtube_api::Form::Regular)
    };
    let like_tint = match rating {
        Rating::Like => palette().accent,
        _ => palette().text,
    };
    let dislike_tint = match rating {
        Rating::Dislike => palette().accent,
        _ => palette().text,
    };
    row! {
        watch.owner.as_ref().map(|owner| owner_card(owner, subscribed));
        spacer().grow(1.0);
        row! {
            button(
                row! {
                    lit(icon(MaterialSymbol::THUMB_UP).extent(Length::px(20.0)).color(like_tint), rating == Rating::Like);
                    watch.likes.clone().map(|likes| text(likes).label().semibold().no_wrap());
                }
                .gap(Space::TIGHT)
                .align_items(Align::Center),
            )
            .secondary()
            .on_press(move |tube: &mut Tube| tube.rate(liked.clone(), Rating::Like))
            .tooltip(tr!("youtube.watch.like"));
            button(lit(icon(MaterialSymbol::THUMB_DOWN).extent(Length::px(20.0)).color(dislike_tint), rating == Rating::Dislike))
                .secondary()
                .icon_only()
                .on_press(move |tube: &mut Tube| tube.rate(disliked.clone(), Rating::Dislike))
                .tooltip(tr!("youtube.watch.dislike"));
        }
        .gap(Space::HAIR);
        button(
            row! {
                icon(MaterialSymbol::SHARE).extent(Length::px(20.0));
                text(tr!("youtube.watch.share")).label().semibold();
            }
            .gap(Space::TIGHT)
            .align_items(Align::Center),
        )
        .secondary()
        .on_press(move |tube: &mut Tube| tube.copy_link(shared.clone()));
        button(
            row! {
                icon(match downloading {
                    true => MaterialSymbol::DOWNLOAD_DONE,
                    false => MaterialSymbol::DOWNLOAD,
                })
                .extent(Length::px(20.0));
                text(tr!("youtube.watch.download")).label().semibold();
            }
            .gap(Space::TIGHT)
            .align_items(Align::Center),
        )
        .secondary()
        .enabled(!downloading && !watch.live)
        .on_press(move |tube: &mut Tube| tube.download(saved.clone()));
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .fill_width()
    .any()
}

pub(crate) fn owner_card(owner: &Owner, subscribed: bool) -> Element {
    let channel = owner.channel.clone();
    let open = channel.id.clone();
    let toggled = channel.id.clone();
    row! {
        container(round(&channel.avatar, &channel.name, 40.0))
            .on_press(move |tube: &mut Tube| {
                if let Some(id) = open.clone() {
                    tube.go(Place::Channel { id, tab: None });
                }
            });
        column! {
            row! {
                text(channel.name.clone()).label().semibold().no_wrap();
                if channel.verified {
                    icon(MaterialSymbol::CHECK_CIRCLE).extent(Length::px(14.0)).color(palette().text_muted);
                }
            }
            .gap(Space::HAIR)
            .align_items(Align::Center);
            owner.subscribers.clone().map(|subscribers| text(subscribers).caption().muted().no_wrap());
        }
        .gap(Space::HAIR);
        subscribe_button(toggled, subscribed);
    }
    .gap(Space::NORMAL)
    .align_items(Align::Center)
    .any()
}

pub(crate) fn subscribe_button(
    channel: Option<youtube_api::ChannelId>,
    subscribed: bool,
) -> Element {
    let Some(channel) = channel else {
        return Element::empty();
    };
    let face = match subscribed {
        true => button(
            row! {
                icon(MaterialSymbol::NOTIFICATIONS).extent(Length::px(18.0));
                text(tr!("youtube.channel.subscribed")).label().semibold();
            }
            .gap(Space::TIGHT)
            .align_items(Align::Center),
        )
        .secondary(),
        false => button(text(tr!("youtube.channel.subscribe")).label().semibold()).primary(),
    };
    motion::swap(
        subscribed,
        face.on_press(move |tube: &mut Tube| tube.subscribe(channel.clone(), !subscribed)),
    )
}

fn description(tube: &Tube, watch: &Watch, open: bool) -> Element {
    let facts = [watch.views.as_deref(), watch.date.as_deref()]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("  ");
    let described = translation::rich(
        &tube.translations,
        &translation::description_item(watch.id.as_str()),
        &watch.description,
    );
    let phase = described.phase;
    let body = motion::swap(phase, described.body);
    let body = match open {
        true => body,
        false => container(body)
            .max_height(Length::px(DESCRIBED_LINES * DESCRIPTION_LINE))
            .clip_content()
            .any(),
    };
    let note = described.note.map(|note| motion::swap(phase, note));
    let chapters = (open && !watch.chapters.is_empty()).then(|| chapters(&watch.chapters));
    container(
        column! {
            text(facts).label().semibold();
            body;
            note;
            chapters;
            button(text(match open {
                true => tr!("youtube.watch.less"),
                false => tr!("youtube.watch.more"),
            }).label().semibold())
            .ghost()
            .small()
            .on_press(|tube: &mut Tube| {
                motion::reshape();
                let view = tube.here_mut();
                view.description_open = !view.description_open;
            });
        }
        .gap(Space::TIGHT)
        .fill_width(),
    )
    .padding(Inset::all(Space::NORMAL))
    .radius(Corner::Panel)
    .background(palette().surface_variant)
    .fill_width()
    .any()
}

fn chapters(chapters: &[Chapter]) -> Element {
    column! {
        text(tr!("youtube.watch.chapters")).label().semibold();
        column_of(
            chapters
                .iter()
                .map(|chapter| {
                    let at = chapter.start;
                    container(
                        row! {
                            if !chapter.thumbnails.is_empty() {
                                framed(&chapter.thumbnails, CHAPTER_THUMB, CHAPTER_THUMB * 9.0 / 16.0, 6.0);
                            }
                            column! {
                                text(chapter.title.clone()).label().semibold();
                                text(format_duration(chapter.start)).caption().accent();
                            }
                            .gap(Space::HAIR)
                            .grow(1.0)
                            .min_width(0.0);
                        }
                        .gap(Space::NORMAL)
                        .align_items(Align::Center)
                        .fill_width(),
                    )
                    .padding(Inset::all(Space::TIGHT))
                    .radius(Corner::Item)
                    .on_press(move |tube: &mut Tube| tube.seek_to(at))
                    .fill_width()
                    .any()
                })
                .collect::<Vec<_>>(),
        )
        .gap(Space::HAIR);
    }
    .gap(Space::TIGHT)
    .fill_width()
    .any()
}

fn related(tube: &Tube, video: &VideoId, watch: Option<&Watch>, queued: bool) -> Element {
    let listing = tube.here().feeds.get(&FeedKey::Related(video.clone()));
    let mut rows: Vec<Element> = Vec::new();
    if let Some(queue) = watch
        .and_then(|watch| watch.queue.as_ref())
        .filter(|_| queued)
    {
        rows.push(queue_panel(queue, video));
    }
    rows.extend(
        listing
            .into_iter()
            .flat_map(|listing| &listing.entries)
            .filter_map(|entry| match entry {
                Entry::Item(Item::Video(related)) if !related.is_short() => {
                    Some(video_row(related, ROW_THUMB, false, None))
                }
                _ => None,
            }),
    );
    if listing.is_none_or(|listing| matches!(listing.status, Status::First | Status::More)) {
        rows.push(
            container(spinner())
                .center()
                .padding(Inset::all(Space::LOOSE))
                .fill_width()
                .any(),
        );
    }
    column_of(rows)
        .gap(Space::SNUG)
        .padding(Inset::edges(
            Space::NONE,
            Space::NONE,
            Space::WIDE,
            Space::NONE,
        ))
        .fill_width()
        .any()
}

fn queue_panel(queue: &youtube_api::Queue, current: &VideoId) -> Element {
    let playlist = queue.id.clone();
    let position = queue.videos.iter().position(|video| &video.id == current);
    let body = column! {
        column! {
            text(queue.title.clone()).label().bold().no_wrap();
            position.map(|at| text(format!("{} / {}", at + 1, queue.videos.len())).caption().muted());
        }
        .gap(Space::HAIR)
        .padding(Inset::all(Space::NORMAL));
        column_of(
            queue
                .videos
                .iter()
                .map(|video| {
                    let chosen = video.clone();
                    let list = playlist.clone();
                    let here = &video.id == current;
                    container(
                        row! {
                            framed(&video.thumbnails, 100.0, 56.0, 6.0);
                            column! {
                                text(video.title.clone()).caption().semibold();
                                video.channel.as_ref().map(|channel| text(channel.name.clone()).caption().muted().no_wrap());
                            }
                            .gap(Space::HAIR)
                            .grow(1.0)
                            .min_width(0.0);
                        }
                        .gap(Space::SNUG)
                        .align_items(Align::Center)
                        .fill_width(),
                    )
                    .padding(Inset::xy(Space::NORMAL, Space::TIGHT))
                    .background(match here {
                        true => palette().selection,
                        false => Color::TRANSPARENT,
                    })
                    .on_press(move |tube: &mut Tube| tube.watch(&chosen, Some(list.clone())))
                    .fill_width()
                    .any()
                })
                .collect::<Vec<_>>(),
        )
        .fill_width();
    }
    .fill_width();
    container(scrollable(body).max_height(Length::px(480.0)).fill_width())
        .radius(Corner::Panel)
        .border(1.0, palette().outline)
        .clip_content()
        .fill_width()
        .any()
}
