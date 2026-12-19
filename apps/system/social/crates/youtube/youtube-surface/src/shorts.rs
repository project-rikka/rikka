use std::ops::Range;
use std::time::{Duration, Instant};

use rikka_app::prelude::*;
use rikka_types::Gradient;
use rikka_widgets::{column, row};
use youtube_api::{Form, Rating, ShortsSequence, Video, VideoId};

use crate::comments;
use crate::controls::{BAR_CLEARANCE, Stage, surface};
use crate::pictures::round;
use crate::tube::Tube;
use crate::watch::subscribe_button;

const AHEAD: usize = 3;
const NEARBY: usize = 2;
const ACTION: f32 = 48.0;
const PANEL: f32 = 420.0;
const MARGIN: f32 = 24.0;
const LEAST_HEIGHT: f32 = 360.0;
const WHEEL_REST: Duration = Duration::from_millis(450);

#[derive(Debug, Default)]
pub(crate) struct Shorts {
    pub(crate) videos: Vec<Video>,
    pub(crate) index: usize,
    continuation: Option<ShortsSequence>,
    loading: bool,
    wants_next: bool,
    wheel: f32,
    wheeled: Option<Instant>,
    pub(crate) failed: Option<String>,
    pub(crate) comments_open: bool,
}

impl Shorts {
    pub(crate) fn seed(&mut self, video: Video) {
        match self.videos.iter().position(|known| known.id == video.id) {
            Some(at) => self.index = at,
            None => {
                self.videos.truncate(self.index + 1);
                self.videos.push(video);
                self.index = self.videos.len() - 1;
                self.continuation = None;
            }
        }
    }

    pub(crate) fn leave(&mut self) {
        self.comments_open = false;
    }

    pub(crate) fn current(&self) -> Option<&Video> {
        self.videos.get(self.index)
    }

    pub(crate) fn nearby(&self) -> impl Iterator<Item = VideoId> + '_ {
        self.videos
            .iter()
            .skip(self.index)
            .take(NEARBY)
            .map(|video| video.id.clone())
    }
}

impl Tube {
    pub(crate) fn open_shorts(&mut self) {
        if self.here_mut().shorts.videos.is_empty()
            || self.here_mut().shorts.index + AHEAD >= self.here_mut().shorts.videos.len()
        {
            self.load_shorts();
        }
        self.play_short();
    }

    fn load_shorts(&mut self) {
        if self.here_mut().shorts.loading {
            return;
        }
        self.here_mut().shorts.loading = true;
        self.here_mut().shorts.failed = None;
        let youtube = self.youtube.clone();
        let from = self.here_mut().shorts.continuation.clone();
        let seed = match from {
            Some(_) => None,
            None => self
                .here_mut()
                .shorts
                .videos
                .last()
                .map(|video| video.id.clone()),
        };
        spawn_keyed(
            "youtube-shorts",
            async move { youtube.shorts(from.as_ref(), seed.as_ref()).await },
            |tube: &mut Tube, sequence: youtube_api::Result<ShortsSequence>| {
                tube.shorts_landed(sequence)
            },
        );
    }

    fn shorts_landed(&mut self, sequence: youtube_api::Result<ShortsSequence>) {
        self.here_mut().shorts.loading = false;
        let sequence = match sequence {
            Ok(sequence) => sequence,
            Err(error) => {
                tracing::warn!("failed to load shorts: {error}");
                self.here_mut().shorts.failed = Some(error.to_string());
                return;
            }
        };
        let known = self.here_mut().shorts.videos.len();
        for id in &sequence.videos {
            if !self
                .here_mut()
                .shorts
                .videos
                .iter()
                .any(|seen| &seen.id == id)
            {
                self.here_mut()
                    .shorts
                    .videos
                    .push(Video::bare(id.clone(), Form::Short));
            }
        }
        let added = self.here_mut().shorts.videos.len() > known;
        let more = sequence.continuation.is_some();
        self.here_mut().shorts.continuation = Some(sequence);
        let watching = self.here_mut().nav.current() == &crate::nav::Place::Shorts;
        let wants_next = std::mem::take(&mut self.here_mut().shorts.wants_next);
        match (known, wants_next) {
            (0, _) if watching => self.play_short(),
            (_, true) if watching && added => self.step_short(true),
            _ => {}
        }
        if added
            && more
            && self.here_mut().shorts.index + AHEAD >= self.here_mut().shorts.videos.len()
        {
            self.load_shorts();
        }
    }

    fn play_short(&mut self) {
        let Some(video) = self.here_mut().shorts.current().cloned() else {
            return;
        };
        self.start_player(video.clone());
        self.prune();
        self.load_details(&video.id, None);
        let shorts = &self.here().shorts;
        if let Some(next) = shorts
            .videos
            .get(shorts.index + 1)
            .map(|next| next.id.clone())
        {
            self.load_details(&next, None);
        }
        if self.here_mut().shorts.comments_open {
            self.here_mut().discussion = None;
            self.open_discussion(&video.id);
        }
    }

    pub(crate) fn step_short(&mut self, forward: bool) {
        let index = match forward {
            true => self.here_mut().shorts.index + 1,
            false => self.here_mut().shorts.index.saturating_sub(1),
        };
        if index == self.here_mut().shorts.index || index >= self.here_mut().shorts.videos.len() {
            if forward {
                self.here_mut().shorts.wants_next = true;
                self.load_shorts();
            }
            return;
        }
        motion::reshape();
        self.here_mut().shorts.index = index;
        if self.here_mut().shorts.index + AHEAD >= self.here_mut().shorts.videos.len() {
            self.load_shorts();
        }
        self.play_short();
    }

    pub(crate) fn wheel_shorts(&mut self, delta: ScrollDelta) {
        let resting = self
            .here()
            .shorts
            .wheeled
            .is_some_and(|at| at.elapsed() < WHEEL_REST);
        if resting {
            skip_view();
            return;
        }
        self.here_mut().shorts.wheel += delta.up();
        if self.here_mut().shorts.wheel.abs() < 1.0 {
            skip_view();
            return;
        }
        let forward = self.here_mut().shorts.wheel < 0.0;
        self.here_mut().shorts.wheel = 0.0;
        self.here_mut().shorts.wheeled = Some(Instant::now());
        self.step_short(forward);
    }

    pub(crate) fn toggle_short_comments(&mut self) {
        motion::reshape();
        self.here_mut().shorts.comments_open = !self.here_mut().shorts.comments_open;
        if self.here_mut().shorts.comments_open
            && let Some(video) = self
                .here_mut()
                .shorts
                .current()
                .map(|video| video.id.clone())
        {
            self.open_discussion(&video);
        }
    }
}

pub(crate) fn view(tube: &Tube) -> Element {
    let Some(video) = tube.here().shorts.current().cloned() else {
        return match &tube.here().shorts.failed {
            Some(reason) => status_page(MaterialSymbol::CLOUD_OFF, reason.clone())
                .fill()
                .any(),
            None => container(spinner()).center().fill().any(),
        };
    };
    let height = (tube.here().size.height - crate::desk::CAPTION - MARGIN * 2.0).max(LEAST_HEIGHT);
    let width = height * 9.0 / 16.0;
    let watch = tube.watch_of(&video.id).cloned();
    let title = watch
        .as_ref()
        .map(|watch| watch.title.clone())
        .filter(|title| !title.is_empty())
        .unwrap_or_else(|| video.title.clone());
    let owner = watch.as_ref().and_then(|watch| watch.owner.clone());
    let subscribed = owner
        .as_ref()
        .and_then(|owner| Some(tube.subscribed_to(owner.channel.id.as_ref()?, owner.subscribed)))
        .unwrap_or(false);
    let caption = column! {
        owner.as_ref().map(|owner| row! {
            round(&owner.channel.avatar, &owner.channel.name, 32.0);
            text(owner.channel.name.clone()).label().semibold().no_wrap().color(Color::WHITE).shrink(1.0).min_width(0.0);
            subscribe_button(owner.channel.id.clone(), subscribed);
        }
        .gap(Space::SNUG)
        .align_items(Align::Center));
        text(title).label().color(Color::WHITE);
    }
    .gap(Space::TIGHT)
    .padding(Inset::edges(Space::WIDE, Space::NORMAL, BAR_CLEARANCE, Space::NORMAL))
    .fill_width();
    let frame = container(
        column_of(vec![
            surface(tube, Stage::Page),
            container(caption)
                .background_gradient(Gradient::linear(
                    std::f32::consts::PI,
                    Color::TRANSPARENT,
                    Color::BLACK.with_alpha(0.7),
                ))
                .pinned(Pin::BottomStart, 0.0, 0.0)
                .fill_width()
                .any(),
        ])
        .fill(),
    )
    .size(Length::px(width), Length::px(height))
    .radius(Corner::Window)
    .clip_content();
    let rating = tube.rating_of(&video.id);
    let likes = watch.as_ref().and_then(|watch| watch.likes.clone());
    let comment_count = watch.as_ref().and_then(|watch| watch.comment_count.clone());
    let liked = video.id.clone();
    let disliked = video.id.clone();
    let link = video.id.short_url();
    let actions = column! {
        action(MaterialSymbol::THUMB_UP, likes.map(Label::from).unwrap_or_else(|| tr!("youtube.watch.like")), rating == Rating::Like)
            .on_press(move |tube: &mut Tube| tube.rate(liked.clone(), Rating::Like));
        action(MaterialSymbol::THUMB_DOWN, tr!("youtube.watch.dislike"), rating == Rating::Dislike)
            .on_press(move |tube: &mut Tube| tube.rate(disliked.clone(), Rating::Dislike));
        action(MaterialSymbol::COMMENT, comment_count.map(Label::from).unwrap_or_else(|| tr!("youtube.comments.title")), tube.here().shorts.comments_open)
            .on_press(|tube: &mut Tube| tube.toggle_short_comments());
        action(MaterialSymbol::SHARE, tr!("youtube.watch.share"), false)
            .on_press(move |tube: &mut Tube| tube.copy_link(link.clone()));
    }
    .gap(Space::NORMAL)
    .align_items(Align::Center);
    let steps = column! {
        button(icon(MaterialSymbol::KEYBOARD_ARROW_UP).extent(Length::px(24.0)))
            .secondary()
            .icon_only()
            .enabled(tube.here().shorts.index > 0)
            .on_press(|tube: &mut Tube| tube.step_short(false))
            .tooltip(tr!("youtube.shorts.previous"));
        button(icon(MaterialSymbol::KEYBOARD_ARROW_DOWN).extent(Length::px(24.0)))
            .secondary()
            .icon_only()
            .on_press(|tube: &mut Tube| tube.step_short(true))
            .tooltip(tr!("youtube.shorts.next"));
    }
    .gap(Space::NORMAL);
    let panel = tube
        .here()
        .shorts
        .comments_open
        .then(|| comments_panel(tube, height))
        .map(|panel| {
            panel
                .transition(slide(Edge::Trailing))
                .keyed("youtube-short-comments")
        });
    container(
        row! {
            motion::through(video.id.clone(), frame);
            container(actions).align_y(Align::End).height(height);
            panel;
            container(steps).align_y(Align::Center).height(height).padding(Inset::xy(Space::LOOSE, Space::NONE));
        }
        .gap(Space::LOOSE)
        .align_items(Align::Center),
    )
    .center()
    .padding(Inset::all(MARGIN))
    .on_chord(Key::ArrowDown, Modifiers::NONE, |tube: &mut Tube| tube.step_short(true))
    .on_chord(Key::ArrowUp, Modifiers::NONE, |tube: &mut Tube| tube.step_short(false))
    .on_scroll(|tube: &mut Tube, delta: ScrollDelta| tube.wheel_shorts(delta))
    .fill()
    .any()
}

fn action(symbol: MaterialSymbol, label: Label, lit: bool) -> Container {
    container(
        column! {
            container(crate::cards::lit(icon(symbol).extent(Length::px(24.0)), lit))
                .center()
                .size(Length::px(ACTION), Length::px(ACTION))
                .radius(ACTION / 2.0)
                .background(palette().surface_variant);
            text(label).caption().semibold().no_wrap();
        }
        .gap(Space::HAIR)
        .align_items(Align::Center),
    )
}

fn comments_panel(tube: &Tube, height: f32) -> Element {
    let Some(discussion) = tube.here().discussion.clone() else {
        return Element::empty();
    };
    let threads = discussion.threads.len();
    let count = threads + 2;
    let video = discussion.video.clone();
    let translations = tube.translations.clone();
    container(
        lazy_column(count, move |slot| match slot.index {
            0 => comments::header(&discussion),
            index if index <= threads => {
                comments::thread(&translations, &discussion, &discussion.threads[index - 1])
            }
            _ => comments::status(&discussion).unwrap_or_else(Element::empty),
        })
        .estimate(80.0)
        .padding(Inset::all(Space::NORMAL))
        .place(&tube.here().comments_place)
        .shows(video)
        .on_visible(move |tube: &mut Tube, shown: Range<usize>| {
            if shown.end + 3 >= count {
                tube.comments_more();
            } else {
                skip_view();
            }
        })
        .fill(),
    )
    .size(Length::px(PANEL), Length::px(height))
    .radius(Corner::Window)
    .background(palette().surface)
    .border(1.0, palette().outline)
    .clip_content()
    .any()
}
