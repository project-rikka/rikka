use std::time::{Duration, Instant};

use std::sync::Arc;

use rikka_app::prelude::*;
use rikka_format::format_duration;
use rikka_types::Gradient;
use rikka_widgets::{column, row};
use youtube_api::Chapter;
use youtube_sponsorblock::Category;
use youtube_stream::CaptionTrack;

use crate::keys::Shortcut;
use crate::player::Player;
use crate::tube::Tube;

const HIDE_AFTER: Duration = Duration::from_secs(3);
const HIDING: &str = "youtube-controls-hide";
const VOLUME_SETTLE: Duration = Duration::from_millis(500);
const KEEPING_VOLUME: &str = "youtube-keep-volume";
const GLYPH: f32 = 22.0;
const VOLUME_WIDTH: f32 = 72.0;
const CAPTION_SIZE: f32 = 20.0;
pub(crate) const BAR_CLEARANCE: f32 = 72.0;
const SKIP_NOTICE_LIFT: f32 = 84.0;
const SPONSOR_GREEN: Color = Color::rgb(0.0, 0.83, 0.0);
const SELF_PROMOTION: Color = Color::rgb(1.0, 1.0, 0.0);
const INTERACTION: Color = Color::rgb(0.8, 0.0, 1.0);
const INTRO: Color = Color::rgb(0.0, 1.0, 1.0);
const OUTRO: Color = Color::rgb(0.01, 0.01, 0.94);
const PREVIEW: Color = Color::rgb(0.0, 0.56, 0.84);
const FILLER: Color = Color::rgb(0.45, 0.0, 1.0);
const OFF_TOPIC: Color = Color::rgb(1.0, 0.6, 0.0);
const SHADE: Color = Color::rgba(0.0, 0.0, 0.0, 0.6);

fn keep_volume(volume: f32) {
    after_keyed(KEEPING_VOLUME, VOLUME_SETTLE, move |tube: &mut Tube| {
        tube.preferences.set_volume(volume);
        skip_view();
    });
}

pub(crate) fn category_color(category: Category) -> Color {
    match category {
        Category::Sponsor => SPONSOR_GREEN,
        Category::SelfPromotion => SELF_PROMOTION,
        Category::Interaction => INTERACTION,
        Category::Intro => INTRO,
        Category::Outro => OUTRO,
        Category::Preview => PREVIEW,
        Category::Filler => FILLER,
        Category::OffTopicMusic => OFF_TOPIC,
        Category::Highlight => Color::rgb(1.0, 0.1, 0.4),
    }
}

pub(crate) fn category_label(category: Category) -> Label {
    match category {
        Category::Sponsor => tr!("youtube.sponsorblock.sponsor"),
        Category::SelfPromotion => tr!("youtube.sponsorblock.selfpromo"),
        Category::Interaction => tr!("youtube.sponsorblock.interaction"),
        Category::Intro => tr!("youtube.sponsorblock.intro"),
        Category::Outro => tr!("youtube.sponsorblock.outro"),
        Category::Preview => tr!("youtube.sponsorblock.preview"),
        Category::Filler => tr!("youtube.sponsorblock.filler"),
        Category::OffTopicMusic => tr!("youtube.sponsorblock.music"),
        Category::Highlight => tr!("youtube.sponsorblock.highlight"),
    }
}

impl Tube {
    pub(crate) fn toggle_play(&mut self) {
        self.play_pause();
        self.wake_controls();
    }

    pub(crate) fn play_pause(&mut self) {
        let resting = self
            .player
            .as_ref()
            .is_some_and(|player| !player.is_playing());
        if !(resting && self.renew_streams(Player::position))
            && let Some(player) = self.player.as_mut()
        {
            player.play_pause();
        }
    }

    pub(crate) fn seek_to(&mut self, at: Duration) {
        self.seek_player(at);
        skip_view();
    }

    pub(crate) fn skip_by(&mut self, seconds: f32) {
        if let Some(target) = self
            .player
            .as_ref()
            .map(|player| player.skip_target(seconds))
        {
            self.seek_player(target);
        }
        self.wake_controls();
    }

    fn seek_player(&mut self, at: Duration) {
        if !self.renew_streams(|_| at)
            && let Some(player) = self.player.as_mut()
        {
            player.seek(at);
        }
    }

    fn renew_streams(&mut self, at: impl FnOnce(&Player) -> Duration) -> bool {
        let youtube = self.youtube.clone();
        let Some(player) = self.player.as_mut() else {
            return false;
        };
        let at = at(player);
        player.refresh_if_stale(at, &youtube)
    }

    pub(crate) fn set_volume(&mut self, volume: f32) {
        if let Some(player) = self.player.as_mut() {
            player.set_volume(volume);
        }
        keep_volume(volume);
    }

    pub(crate) fn nudge_volume(&mut self, up: bool) {
        if let Some(player) = self.player.as_mut() {
            player.nudge_volume(up);
            keep_volume(player.volume());
        }
        self.wake_controls();
    }

    pub(crate) fn toggle_mute(&mut self) {
        if let Some(player) = self.player.as_mut() {
            player.toggle_mute();
        }
    }

    pub(crate) fn set_ceiling(&mut self, ceiling: Option<u32>) {
        let heard = self.heard.clone();
        let renewed = self.renew_streams(Player::position);
        if let Some(player) = self.player.as_mut() {
            match renewed {
                true => player.ceiling = ceiling,
                false => player.set_ceiling(ceiling, &heard),
            }
        }
    }

    pub(crate) fn set_voice(&mut self, voice: Option<String>) {
        let heard = self.heard.clone();
        let renewed = self.renew_streams(Player::position);
        if let Some(player) = self.player.as_mut() {
            match renewed {
                true => player.voice = voice,
                false => player.set_voice(voice, &heard),
            }
        }
    }

    pub(crate) fn show_track(&mut self, track: Option<CaptionTrack>) {
        let youtube = self.youtube.clone();
        let Some(player) = self.player.as_mut() else {
            return;
        };
        match track {
            Some(track) => {
                self.preferences.set_caption_language(&track.language);
                player.show_track(track, &youtube);
            }
            None => player.hide_captions(),
        }
        let shown = player.shown.is_some();
        self.preferences.set_captions(shown);
    }

    pub(crate) fn toggle_captions(&mut self) {
        let Some(player) = self.player.as_ref() else {
            return;
        };
        let next = match player.shown {
            Some(_) => None,
            None => player.preferred_track(),
        };
        if next.is_none() && player.shown.is_none() {
            self.notify(tr!("youtube.player.no-captions").to_string());
            return;
        }
        self.show_track(next);
    }

    pub(crate) fn toggle_autoplay(&mut self) {
        let autoplay = !self.preferences.autoplay();
        self.preferences.set_autoplay(autoplay);
    }

    pub(crate) fn toggle_theater(&mut self) {
        let theater = !self.preferences.theater();
        self.preferences.set_theater(theater);
    }

    pub(crate) fn toggle_fullscreen(&mut self) {
        let entering = !self.is_fullscreen();
        self.fullscreen = entering.then(Tube::here_id);
        request_window(WindowRequest::Fullscreen(entering));
    }

    pub(crate) fn settle_fullscreen(&mut self) {
        if self
            .fullscreen
            .is_some_and(|view| self.showing_view() != Some(view))
        {
            self.fullscreen = None;
            request_window(WindowRequest::Fullscreen(false));
        }
    }

    pub(crate) fn leave_fullscreen(&mut self) {
        if self.fullscreen.take().is_some() {
            request_window(WindowRequest::Fullscreen(false));
        } else {
            skip_view();
        }
    }

    pub(crate) fn play_next(&mut self) {
        if let Some(next) = self.up_next().cloned() {
            let playlist = self.queue_id();
            self.watch(&next, playlist);
        }
    }

    pub(crate) fn undo_skip(&mut self) {
        if let Some(player) = self.player.as_mut() {
            player.undo_skip();
        }
    }

    pub(crate) fn wake_controls(&mut self) {
        let shown = std::mem::replace(&mut self.here_mut().controls, true);
        after_keyed(HIDING, HIDE_AFTER, |tube: &mut Tube| {
            let playing = tube.player.as_ref().is_some_and(Player::is_playing);
            if !playing || !tube.here().controls {
                skip_view();
                return;
            }
            tube.here_mut().controls = false;
        });
        if shown {
            skip_view();
        }
    }

    pub(crate) fn controls_left(&mut self) {
        let playing = self.player.as_ref().is_some_and(Player::is_playing);
        if !playing || !self.here_mut().controls {
            skip_view();
            return;
        }
        self.here_mut().controls = false;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stage {
    Page,
    Mini,
}

pub(crate) fn surface(tube: &Tube, stage: Stage) -> Element {
    let Some(player) = &tube.player else {
        return container(spacer()).background(Color::BLACK).fill().any();
    };
    let mut layers = picture(player);
    layers.push(captions(tube).position(0.0, 0.0).fill().any());
    if stage == Stage::Mini {
        return container(column_of(layers).fill())
            .background(Color::BLACK)
            .on_press(|tube: &mut Tube| tube.reopen_watch())
            .clip_content()
            .fill()
            .any();
    }
    let shown = tube.here().controls || !player.is_playing();
    layers.push(match shown {
        true => overlay(tube)
            .fill()
            .transition(motion::fade())
            .keyed("youtube-controls")
            .any(),
        false => spacer().fill().any(),
    });
    if let Some(skipped) = &player.skipped {
        layers.push(skip_notice(skipped.category));
    }
    container(column_of(layers).fill())
        .background(Color::BLACK)
        .on_motion(|tube: &mut Tube| tube.wake_controls())
        .on_hover(|tube: &mut Tube, inside: bool| match inside {
            true => tube.wake_controls(),
            false => tube.controls_left(),
        })
        .on_press(|tube: &mut Tube| tube.toggle_play())
        .clip_content()
        .fill()
        .any()
}

fn picture(player: &Player) -> Vec<Element> {
    let mut layers: Vec<Element> = Vec::new();
    let opening = match player.controller() {
        Some(controller) => {
            layers.push(
                video(controller)
                    .fit(ImageFit::Contain)
                    .position(0.0, 0.0)
                    .fill()
                    .any(),
            );
            controller.state() == VideoState::Opening
        }
        None => true,
    };
    if let Some(reason) = player.failure() {
        layers.push(
            container(
                column! {
                    icon(MaterialSymbol::ERROR).extent(Length::px(40.0)).color(Color::WHITE);
                    text(reason).label().color(Color::WHITE).align(TextAlign::Center);
                }
                .gap(Space::NORMAL)
                .align_items(Align::Center)
                .max_width(Length::px(480.0)),
            )
            .center()
            .background(Color::BLACK)
            .position(0.0, 0.0)
            .fill()
            .any(),
        );
        return layers;
    }
    if opening && let Some(still) = crate::pictures::picture(&player.video.thumbnails, 1280.0) {
        layers.push(
            image(still)
                .fit(ImageFit::Contain)
                .position(0.0, 0.0)
                .fill()
                .any(),
        );
    }
    if player.is_buffering() || matches!(player.status, crate::player::Status::Resolving) {
        layers.push(
            container(spinner().color(Color::WHITE))
                .center()
                .position(0.0, 0.0)
                .fill()
                .any(),
        );
    }
    layers
}

fn captions(tube: &Tube) -> Element {
    let Some(player) = &tube.player else {
        return Element::empty();
    };
    let (Some(captions), Some(watch)) = (player.captions(), player.clock()) else {
        return Element::empty();
    };
    let size = match tube.is_fullscreen() {
        true => CAPTION_SIZE * 1.5,
        false => CAPTION_SIZE,
    };
    live_observed(move || {
        let Some(line) = captions.at(watch.position()) else {
            return Element::empty();
        };
        container(
            container(
                text(line)
                    .text_size(size)
                    .color(Color::WHITE)
                    .align(TextAlign::Center),
            )
            .padding(Inset::xy(Space::SNUG, Space::HAIR))
            .background(Color::BLACK.with_alpha(0.75))
            .radius(Corner::Detail),
        )
        .align_x(Align::Center)
        .align_y(Align::End)
        .padding(Inset::edges(
            Space::NONE,
            Space::WIDE,
            BAR_CLEARANCE,
            Space::WIDE,
        ))
        .fill()
        .any()
    })
    .fill()
    .any()
}

fn skip_notice(category: Category) -> Element {
    container(
        container(
            row! {
                text(tr!("youtube.sponsorblock.skipped", category = category_label(category).to_string().as_str()))
                    .label()
                    .color(Color::WHITE)
                    .no_wrap();
                button(text(tr!("youtube.sponsorblock.undo")).label())
                    .ghost()
                    .small()
                    .on_press(|tube: &mut Tube| tube.undo_skip());
            }
            .gap(Space::NORMAL)
            .align_items(Align::Center),
        )
        .padding(Inset::xy(Space::NORMAL, Space::TIGHT))
        .radius(Corner::Control)
        .background(SHADE),
    )
    .pinned(Pin::BottomEnd, Space::LOOSE.px(), SKIP_NOTICE_LIFT)
    .transition(motion::fade())
    .keyed("youtube-skipped")
    .any()
}

fn glyph(symbol: MaterialSymbol) -> Icon {
    icon(symbol).extent(Length::px(GLYPH)).color(Color::WHITE)
}

fn overlay(tube: &Tube) -> Element {
    let Some(player) = &tube.player else {
        return Element::empty();
    };
    let duration = player.duration();
    let live = player.is_live();
    let playing = player.is_playing();
    let spans: Arc<[SeekSpan]> = player
        .segments
        .all()
        .iter()
        .filter(|segment| segment.span.end > segment.span.start)
        .map(|segment| SeekSpan {
            span: segment.span.clone(),
            color: category_color(segment.category).with_alpha(0.85),
        })
        .collect();
    let starts: Arc<[Duration]> = player
        .chapters
        .iter()
        .map(|chapter| chapter.start)
        .collect();
    let chapters: Arc<[Chapter]> = player.chapters.iter().cloned().collect();
    let short = player.video.is_short();
    let watch = player.clock();
    let seek = match (live, duration, watch.clone()) {
        (false, Some(duration), Some(watch)) => Some(
            live_observed(move || {
                seek_bar(watch.position(), duration)
                    .running_since(playing.then(Instant::now))
                    .spans(Arc::clone(&spans))
                    .chapters(Arc::clone(&starts))
                    .on_seek(|tube: &mut Tube, at: Duration| tube.seek_to(at))
                    .on_scrub(|tube: &mut Tube, at: Duration| tube.seek_to(at))
                    .fill_width()
            })
            .fill_width()
            .any(),
        ),
        _ => None,
    };
    let time = match (live, watch) {
        (true, _) => row! {
            icon(MaterialSymbol::FIBER_MANUAL_RECORD).extent(Length::px(12.0)).color(palette().danger);
            text(tr!("youtube.video.live")).label().semibold().color(Color::WHITE).no_wrap();
        }
        .gap(Space::HAIR)
        .align_items(Align::Center)
        .any(),
        (false, None) => Element::empty(),
        (false, Some(watch)) => live_observed(move || {
            let position = watch.position();
            let elapsed = match duration {
                Some(duration) => {
                    format!("{} / {}", format_duration(position), format_duration(duration))
                }
                None => format_duration(position),
            };
            let chapter = chapters
                .iter()
                .rev()
                .find(|chapter| chapter.start <= position)
                .map(|chapter| format!("• {}", chapter.title));
            row! {
                text(elapsed).label().tabular().color(Color::WHITE).no_wrap();
                chapter.map(|chapter| text(chapter).label().color(Color::WHITE).no_wrap().shrink(1.0).min_width(0.0));
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
        })
        .shrink(1.0)
        .min_width(0.0)
        .any(),
    };
    let volume_symbol = match player.is_muted() {
        true => MaterialSymbol::VOLUME_OFF,
        false => MaterialSymbol::VOLUME_UP,
    };
    let caption_symbol = match player.shown.is_some() {
        true => MaterialSymbol::CLOSED_CAPTION,
        false => MaterialSymbol::CLOSED_CAPTION_DISABLED,
    };
    let screen_symbol = match tube.is_fullscreen() {
        true => MaterialSymbol::FULLSCREEN_EXIT,
        false => MaterialSymbol::FULLSCREEN,
    };
    let has_next = !short && tube.up_next().is_some();
    let bar = column! {
        seek;
        row! {
            button(glyph(if playing { MaterialSymbol::PAUSE } else { MaterialSymbol::PLAY_ARROW }))
                .ghost()
                .icon_only()
                .on_press(|tube: &mut Tube| tube.toggle_play())
                .tooltip(Tooltip::new(if playing { tr!("youtube.player.pause") } else { tr!("youtube.player.play") }).shortcut(Shortcut::Play.chord()));
            if has_next {
                button(glyph(MaterialSymbol::SKIP_NEXT))
                    .ghost()
                    .icon_only()
                    .on_press(|tube: &mut Tube| tube.play_next())
                    .tooltip(Tooltip::new(tr!("youtube.player.next")).shortcut(Shortcut::Next.chord()));
            }
            button(glyph(volume_symbol))
                .ghost()
                .icon_only()
                .on_press(|tube: &mut Tube| tube.toggle_mute())
                .tooltip(Tooltip::new(tr!("youtube.player.mute")).shortcut(Shortcut::Mute.chord()));
            slider(if player.is_muted() { 0.0 } else { player.volume() })
                .range(0.0..=1.0)
                .on_change(|tube: &mut Tube, volume: f32| tube.set_volume(volume))
                .width(VOLUME_WIDTH);
            time;
            spacer().grow(1.0);
            button(glyph(caption_symbol))
                .ghost()
                .icon_only()
                .on_press(|tube: &mut Tube| tube.toggle_captions())
                .tooltip(Tooltip::new(tr!("youtube.player.captions")).shortcut(Shortcut::Captions.chord()));
            settings_button(tube, player);
            if !short {
                button(glyph(MaterialSymbol::CROP_16_9))
                    .ghost()
                    .icon_only()
                    .on_press(|tube: &mut Tube| tube.toggle_theater())
                    .tooltip(Tooltip::new(tr!("youtube.player.theater")).shortcut(Shortcut::Theater.chord()));
                button(glyph(screen_symbol))
                    .ghost()
                    .icon_only()
                    .on_press(|tube: &mut Tube| tube.toggle_fullscreen())
                    .tooltip(Tooltip::new(tr!("youtube.player.fullscreen")).shortcut(Shortcut::Fullscreen.chord()));
            }
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center)
        .fill_width();
    }
    .padding(Inset::xy(Space::NORMAL, Space::TIGHT))
    .fill_width();
    container(
        container(bar)
            .background_gradient(Gradient::linear(
                std::f32::consts::PI,
                Color::TRANSPARENT,
                Color::BLACK.with_alpha(0.75),
            ))
            .padding(Inset::edges(
                Space::WIDE,
                Space::NONE,
                Space::NONE,
                Space::NONE,
            ))
            .fill_width(),
    )
    .align_y(Align::End)
    .fill()
    .any()
}

fn settings_button(tube: &Tube, player: &Player) -> impl View {
    let tiers = player.tiers();
    let playing = player.playing_tier();
    let ceiling = player.ceiling;
    let voices = player.voices();
    let voice = player.voice.clone();
    let tracks = player.tracks();
    let shown = player.shown.as_ref().map(|shown| shown.track.url.clone());
    let autoplay = tube.preferences.autoplay();
    let short = player.video.is_short();
    menu_button(glyph(MaterialSymbol::SETTINGS), move || {
        let mut items = Vec::new();
        if !short {
            items.push(
                menu_item(tr!("youtube.player.autoplay"))
                    .icon(MaterialSymbol::AUTOPLAY)
                    .selected(autoplay)
                    .on_press(|tube: &mut Tube| tube.toggle_autoplay()),
            );
        }
        let mut quality = vec![
            menu_item(match playing.filter(|_| ceiling.is_none()) {
                Some(tier) => tr!(
                    "youtube.player.quality-auto-at",
                    tier = tier.to_string().as_str()
                ),
                None => tr!("youtube.player.quality-auto"),
            })
            .selected(ceiling.is_none())
            .on_press(|tube: &mut Tube| tube.set_ceiling(None)),
        ];
        quality.extend(tiers.iter().map(|tier| {
            let tier = *tier;
            menu_item(format!("{tier}p"))
                .selected(ceiling == Some(tier))
                .on_press(move |tube: &mut Tube| tube.set_ceiling(Some(tier)))
        }));
        items.push(
            menu_item(match playing {
                Some(tier) => tr!(
                    "youtube.player.quality-now",
                    tier = tier.to_string().as_str()
                ),
                None => tr!("youtube.player.quality"),
            })
            .icon(MaterialSymbol::TUNE)
            .items(quality),
        );
        if !tracks.is_empty() {
            let mut captions = vec![
                menu_item(tr!("youtube.player.captions-off"))
                    .selected(shown.is_none())
                    .on_press(|tube: &mut Tube| tube.show_track(None)),
            ];
            captions.extend(tracks.iter().map(|track| {
                let chosen = track.clone();
                let name = match track.automatic {
                    true => tr!("youtube.player.automatic", name = track.name.as_str()),
                    false => Label::from(track.name.clone()),
                };
                menu_item(name)
                    .selected(shown.as_deref() == Some(track.url.as_str()))
                    .on_press(move |tube: &mut Tube| tube.show_track(Some(chosen.clone())))
            }));
            items.push(
                menu_item(tr!("youtube.player.captions"))
                    .icon(MaterialSymbol::SUBTITLES)
                    .items(captions),
            );
        }
        if !voices.is_empty() {
            let choices = voices.iter().map(|name| {
                let picked = name.clone();
                menu_item(name.clone())
                    .selected(voice.as_deref() == Some(name.as_str()))
                    .on_press(move |tube: &mut Tube| tube.set_voice(Some(picked.clone())))
            });
            items.push(
                menu_item(tr!("youtube.player.audio-track"))
                    .icon(MaterialSymbol::RECORD_VOICE_OVER)
                    .items(choices.collect::<Vec<_>>()),
            );
        }
        items
    })
    .ghost()
    .icon_only()
    .indicator(false)
    .tooltip(tr!("youtube.player.settings"))
}
