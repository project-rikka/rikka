use std::collections::HashMap;

use rikka_app::prelude::*;
use rikka_widgets::{column, row};
use social_surface::Translations;
use youtube_api::{Comment, Comments, Continuation, Sorting, Thread, VideoId};

use crate::nav::Place;
use crate::pictures::round;
use crate::translation;
use crate::tube::Tube;

const AVATAR: f32 = 40.0;
const REPLY_AVATAR: f32 = 24.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Phase {
    Waiting,
    Loading,
    Idle,
    More,
    Failed(String),
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Replies {
    pub(crate) open: bool,
    pub(crate) loading: bool,
    pub(crate) threads: Vec<Thread>,
    pub(crate) continuation: Option<Continuation>,
}

#[derive(Clone, Debug)]
pub(crate) struct Discussion {
    pub(crate) video: VideoId,
    pub(crate) count: Option<String>,
    pub(crate) sortings: Vec<Sorting>,
    pub(crate) threads: Vec<Thread>,
    pub(crate) continuation: Option<Continuation>,
    pub(crate) phase: Phase,
    pub(crate) replies: HashMap<String, Replies>,
}

impl Discussion {
    pub(crate) fn new(video: VideoId) -> Discussion {
        Discussion {
            video,
            count: None,
            sortings: Vec::new(),
            threads: Vec::new(),
            continuation: None,
            phase: Phase::Waiting,
            replies: HashMap::new(),
        }
    }

    pub(crate) fn needs_start(&self) -> bool {
        self.phase == Phase::Waiting
    }

    pub(crate) fn begin(&mut self, count: Option<String>) {
        self.count = count;
        self.phase = Phase::Loading;
    }

    pub(crate) fn grow(&mut self) -> Option<Continuation> {
        if self.phase != Phase::Idle {
            return None;
        }
        let continuation = self.continuation.clone()?;
        self.phase = Phase::More;
        Some(continuation)
    }

    pub(crate) fn sort(&mut self, index: usize) -> Option<Continuation> {
        let sorting = self.sortings.get(index)?;
        if sorting.selected {
            return None;
        }
        let start = sorting.continuation.clone();
        for (at, sorting) in self.sortings.iter_mut().enumerate() {
            sorting.selected = at == index;
        }
        self.threads.clear();
        self.replies.clear();
        self.continuation = None;
        self.phase = Phase::Loading;
        Some(start)
    }

    pub(crate) fn toggle(&mut self, thread: &str) -> Option<Continuation> {
        let first = self
            .threads
            .iter()
            .find(|candidate| candidate.comment.id == thread)
            .and_then(|candidate| candidate.replies.clone());
        let replies = self.replies.entry(thread.to_owned()).or_default();
        replies.open = !replies.open;
        if !replies.open || !replies.threads.is_empty() || replies.loading {
            return None;
        }
        replies.loading = true;
        first
    }

    pub(crate) fn grow_replies(&mut self, thread: &str) -> Option<Continuation> {
        let replies = self.replies.get_mut(thread)?;
        if replies.loading {
            return None;
        }
        let continuation = replies.continuation.clone()?;
        replies.loading = true;
        Some(continuation)
    }

    pub(crate) fn landed(&mut self, thread: Option<&str>, comments: youtube_api::Result<Comments>) {
        let comments = match comments {
            Ok(comments) => comments,
            Err(error) => {
                tracing::warn!("failed to load comments: {error}");
                match thread.and_then(|thread| self.replies.get_mut(thread)) {
                    Some(replies) => replies.loading = false,
                    None if self.phase == Phase::More => self.phase = Phase::Idle,
                    None => self.phase = Phase::Failed(error.to_string()),
                }
                return;
            }
        };
        if let Some(thread) = thread {
            let replies = self.replies.entry(thread.to_owned()).or_default();
            replies.threads.extend(comments.threads);
            replies.continuation = comments.continuation;
            replies.loading = false;
            return;
        }
        if comments.count.is_some() {
            self.count = comments.count;
        }
        if !comments.sortings.is_empty() {
            self.sortings = comments.sortings;
        }
        self.threads.extend(comments.threads);
        self.continuation = comments.continuation;
        self.phase = Phase::Idle;
    }
}

pub(crate) fn header(discussion: &Discussion) -> Element {
    let sortings: Vec<(String, bool)> = discussion
        .sortings
        .iter()
        .map(|sorting| (sorting.title.clone(), sorting.selected))
        .collect();
    let count = discussion
        .count
        .clone()
        .map_or_else(|| tr!("youtube.comments.title"), Label::from);
    row! {
        text(count).heading().bold().no_wrap();
        if !sortings.is_empty() {
            menu_button(
                row! {
                    icon(MaterialSymbol::SORT).extent(Length::px(18.0));
                    text(tr!("youtube.comments.sort")).label();
                }
                .gap(Space::TIGHT)
                .align_items(Align::Center),
                move || {
                    sortings
                        .iter()
                        .enumerate()
                        .map(|(index, (title, selected))| {
                            menu_item(title.clone())
                                .selected(*selected)
                                .on_press(move |tube: &mut Tube| tube.sort_comments(index))
                        })
                        .collect()
                },
            )
            .ghost()
            .small();
        }
    }
    .gap(Space::LOOSE)
    .align_items(Align::Center)
    .padding(Inset::edges(
        Space::LOOSE,
        Space::NONE,
        Space::NORMAL,
        Space::NONE,
    ))
    .fill_width()
    .any()
}

pub(crate) fn status(discussion: &Discussion) -> Option<Element> {
    match &discussion.phase {
        Phase::Loading | Phase::More => Some(
            container(spinner())
                .center()
                .padding(Inset::all(Space::LOOSE))
                .fill_width()
                .any(),
        ),
        Phase::Failed(reason) => Some(
            text(tr!("youtube.comments.failed", reason = reason.as_str()))
                .caption()
                .danger()
                .any(),
        ),
        Phase::Idle if discussion.threads.is_empty() => {
            Some(text(tr!("youtube.comments.none")).caption().muted().any())
        }
        Phase::Waiting | Phase::Idle => None,
    }
}

pub(crate) fn thread(
    translations: &Translations,
    discussion: &Discussion,
    thread: &Thread,
) -> Element {
    let replies = discussion.replies.get(&thread.comment.id);
    let open = replies.is_some_and(|replies| replies.open);
    let id = thread.comment.id.clone();
    let more_id = id.clone();
    column! {
        comment(translations, &thread.comment, AVATAR);
        if let Some(count) = thread.replies.as_ref().and(thread.comment.replies.clone()) {
            container(
                button(
                    row! {
                        icon(match open {
                            true => MaterialSymbol::EXPAND_LESS,
                            false => MaterialSymbol::EXPAND_MORE,
                        })
                        .extent(Length::px(18.0))
                        .color(palette().accent);
                        text(tr!("youtube.comments.replies", count = count.as_str())).label().accent();
                    }
                    .gap(Space::TIGHT)
                    .align_items(Align::Center),
                )
                .ghost()
                .small()
                .on_press(move |tube: &mut Tube| tube.toggle_replies(id.clone())),
            )
            .padding(Inset::edges(Space::NONE, Space::NONE, Space::NONE, AVATAR + 12.0));
        }
        if let Some(replies) = replies.filter(|replies| replies.open) {
            motion::unfold(
                "replies",
                column_of(replies.threads.iter().map(|reply| comment(translations, &reply.comment, REPLY_AVATAR)).collect::<Vec<_>>())
                    .gap(Space::NORMAL)
                    .padding(Inset::edges(Space::TIGHT, Space::NONE, Space::NONE, AVATAR + 12.0))
                    .fill_width(),
            );
            if replies.loading {
                container(spinner()).padding(Inset::edges(Space::NONE, Space::NONE, Space::NONE, AVATAR + 12.0));
            } else if replies.continuation.is_some() {
                container(
                    button(text(tr!("youtube.comments.more-replies")).label().accent())
                        .ghost()
                        .small()
                        .on_press(move |tube: &mut Tube| tube.more_replies(more_id.clone())),
                )
                .padding(Inset::edges(Space::NONE, Space::NONE, Space::NONE, AVATAR + 12.0));
            }
        }
    }
    .gap(Space::TIGHT)
    .padding(Inset::edges(Space::NONE, Space::NONE, Space::TIGHT, Space::NONE))
    .fill_width()
    .any()
}

fn comment(translations: &Translations, comment: &Comment, side: f32) -> Element {
    let said = translation::rich(
        translations,
        &translation::comment_item(&comment.id),
        &comment.text,
    );
    let channel = comment.author_channel.clone();
    let face = container(round(&comment.avatar, &comment.author, side));
    let face = match channel.clone() {
        Some(id) => face
            .on_press(move |tube: &mut Tube| {
                tube.go(Place::Channel {
                    id: id.clone(),
                    tab: None,
                })
            })
            .any(),
        None => face.any(),
    };
    let author = match comment.creator {
        true => container(
            text(comment.author.clone())
                .caption()
                .semibold()
                .color(palette().on_accent),
        )
        .padding(Inset::xy(Space::TIGHT, Space::HAIR))
        .radius(Corner::Control)
        .background(palette().text_muted)
        .any(),
        false => text(comment.author.clone())
            .caption()
            .semibold()
            .no_wrap()
            .any(),
    };
    row! {
        face;
        column! {
            if comment.pinned {
                row! {
                    icon(MaterialSymbol::PUSH_PIN).extent(Length::px(14.0)).color(palette().text_muted);
                    text(tr!("youtube.comments.pinned")).caption().muted();
                }
                .gap(Space::HAIR)
                .align_items(Align::Center);
            }
            row! {
                author;
                if comment.verified {
                    icon(MaterialSymbol::CHECK_CIRCLE).extent(Length::px(12.0)).color(palette().text_muted);
                }
                text(comment.published.clone()).caption().muted().no_wrap();
            }
            .gap(Space::TIGHT)
            .align_items(Align::Center);
            said.body;
            said.note;
            row! {
                icon(MaterialSymbol::THUMB_UP).extent(Length::px(16.0)).color(palette().text_muted);
                comment.likes.clone().map(|likes| text(likes).caption().muted().no_wrap());
                icon(MaterialSymbol::THUMB_DOWN).extent(Length::px(16.0)).color(palette().text_muted);
                if comment.hearted {
                    icon(MaterialSymbol::FAVORITE).extent(Length::px(16.0)).color(palette().danger);
                }
            }
            .gap(Space::TIGHT)
            .align_items(Align::Center);
        }
        .gap(Space::HAIR)
        .grow(1.0)
        .min_width(0.0);
    }
    .gap(Space::NORMAL)
    .align_items(Align::Start)
    .fill_width()
    .any()
}
