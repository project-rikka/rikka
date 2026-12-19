use std::sync::Arc;
use std::time::{Duration, Instant};

use rikka_app::prelude::*;
use rikka_format::format_duration;
use rikka_types::Gradient;
use rikka_widgets::{column, row};

use crate::danmaku::{Moment, danmaku_layer};
use crate::hub::Bili;
use crate::player::{Player, Status};
use crate::preferences::{AREAS, CodecChoice, OPACITIES, SCALES, SPEEDS};

const GLYPH: f32 = 22.0;
const VOLUME_WIDTH: f32 = 72.0;
const CAPTION_SIZE: f32 = 20.0;
const BAR_CLEARANCE: f32 = 72.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stage {
    Page,
    Mini,
}

pub(crate) fn surface(bili: &Bili, stage: Stage) -> Element {
    bili.playing.read();
    let Some(player) = &bili.player else {
        return container(spacer()).background(Color::BLACK).fill().any();
    };
    let mut layers = picture(player);
    bili.chosen.read();
    let choices = &bili.preferences.choices.danmaku;
    if choices.shown {
        layers.push(danmaku(player, choices.settings(), choices.opacity()));
    }
    layers.push(subtitles(bili, player));
    if stage == Stage::Mini {
        return container(column_of(layers).fill())
            .background(Color::BLACK)
            .on_press(Bili::reopen_playing)
            .clip_content()
            .fill()
            .any();
    }
    let shown = *bili.here().controls || !player.is_playing();
    layers.push(match shown {
        true => overlay(bili, player)
            .fill()
            .transition(motion::fade())
            .keyed("bilibili-controls")
            .any(),
        false => spacer().fill().any(),
    });
    container(column_of(layers).fill())
        .background(Color::BLACK)
        .on_motion(Bili::wake_controls)
        .on_hover(|bili: &mut Bili, inside: bool| match inside {
            true => bili.wake_controls(),
            false => bili.controls_left(),
        })
        .on_press(Bili::toggle_play)
        .clip_content()
        .fill()
        .any()
}

fn centred(content: Element) -> Element {
    container(content).center().position(0.0, 0.0).fill().any()
}

fn picture(player: &Player) -> Vec<Element> {
    player.read();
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
    if player.status == Status::Offline {
        layers.push(
            container(
                column! {
                    icon(MaterialSymbol::LIVE_TV).extent(Length::px(40.0)).color(Color::WHITE);
                    text(tr!("bilibili.live.offline")).label().color(Color::WHITE);
                }
                .gap(Space::NORMAL)
                .align_items(Align::Center),
            )
            .center()
            .background(Color::BLACK.with_alpha(0.6))
            .position(0.0, 0.0)
            .fill()
            .any(),
        );
        return layers;
    }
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
    let cover = player.subject.cover();
    if opening && !cover.is_empty() {
        layers.push(
            container(crate::pictures::framed(cover, 960.0, 540.0, 0.0))
                .center()
                .position(0.0, 0.0)
                .fill()
                .any(),
        );
    }
    if player.is_buffering() {
        layers.push(centred(spinner().color(Color::WHITE).any()));
    }
    layers
}

fn danmaku(player: &Player, settings: bilibili_danmaku::Settings, opacity: f32) -> Element {
    let feed = Arc::clone(&player.danmaku);
    match (player.is_live(), player.clock()) {
        (true, _) => {
            let origin = player.live_origin;
            live_observed(move || {
                danmaku_layer(
                    feed.snapshot(),
                    Moment::Live { origin },
                    settings.clone(),
                    opacity,
                )
                .fill()
            })
            .position(0.0, 0.0)
            .fill()
            .any()
        }
        (false, Some(clock)) => {
            let playing = player.is_playing();
            live_observed(move || {
                danmaku_layer(
                    feed.snapshot(),
                    Moment::Video {
                        position: clock.position(),
                        at: Instant::now(),
                        playing,
                    },
                    settings.clone(),
                    opacity,
                )
                .fill()
            })
            .position(0.0, 0.0)
            .fill()
            .any()
        }
        (false, None) => Element::empty(),
    }
}

fn subtitles(bili: &Bili, player: &Player) -> Element {
    let (Some(subtitle), Some(clock)) = (player.subtitle(), player.clock()) else {
        return Element::empty();
    };
    let size = match bili.is_fullscreen() {
        true => CAPTION_SIZE * 1.5,
        false => CAPTION_SIZE,
    };
    live_observed(move || {
        let Some(line) = subtitle.at(clock.position()) else {
            return Element::empty();
        };
        container(
            container(
                text(line.to_owned())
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
    .position(0.0, 0.0)
    .fill()
    .any()
}

fn glyph(symbol: MaterialSymbol) -> Icon {
    icon(symbol).extent(Length::px(GLYPH)).color(Color::WHITE)
}

fn overlay(bili: &Bili, player: &Player) -> Element {
    let duration = player.duration();
    let live = player.is_live();
    let playing = player.is_playing();
    let clock = player.clock();
    let starts: Arc<[Duration]> = player
        .chapters
        .iter()
        .map(|chapter| chapter.start)
        .collect();
    let chapters = player.chapters.clone();
    let seek = match (live, duration, clock.clone()) {
        (false, Some(duration), Some(clock)) => Some(
            live_observed(move || {
                seek_bar(clock.position(), duration)
                    .running_since(playing.then(Instant::now))
                    .chapters(Arc::clone(&starts))
                    .on_seek(|bili: &mut Bili, at: Duration| bili.seek_to(at))
                    .on_scrub(|bili: &mut Bili, at: Duration| bili.seek_to(at))
                    .fill_width()
            })
            .fill_width()
            .any(),
        ),
        _ => None,
    };
    let time = match (live, clock) {
        (true, _) => row! {
            icon(MaterialSymbol::FIBER_MANUAL_RECORD).extent(Length::px(12.0)).color(palette().danger);
            text(tr!("bilibili.live.badge")).label().semibold().color(Color::WHITE).no_wrap();
            player.log.audience().map(|audience| text(audience).caption().color(Color::WHITE).no_wrap());
        }
        .gap(Space::HAIR)
        .align_items(Align::Center)
        .any(),
        (false, None) => Element::empty(),
        (false, Some(clock)) => live_observed(move || {
            let position = clock.position();
            let elapsed = match duration {
                Some(duration) => format!("{} / {}", format_duration(position), format_duration(duration)),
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
    let screen_symbol = match bili.is_fullscreen() {
        true => MaterialSymbol::FULLSCREEN_EXIT,
        false => MaterialSymbol::FULLSCREEN,
    };
    let danmaku_shown = bili.preferences.choices.danmaku.shown;
    let has_next = !live && bili.up_next().is_some();
    let bar = column! {
        seek;
        row! {
            button(glyph(if playing { MaterialSymbol::PAUSE } else { MaterialSymbol::PLAY_ARROW }))
                .ghost()
                .icon_only()
                .on_press(Bili::toggle_play)
                .tooltip(Tooltip::new(if playing { tr!("bilibili.player.pause") } else { tr!("bilibili.player.play") }).shortcut(crate::keys::Shortcut::Play.chord()));
            if has_next {
                button(glyph(MaterialSymbol::SKIP_NEXT))
                    .ghost()
                    .icon_only()
                    .on_press(|bili: &mut Bili| {
                        if let Some(next) = bili.up_next() {
                            bili.go(next);
                        }
                    })
                    .tooltip(tr!("bilibili.player.next"));
            }
            button(glyph(volume_symbol))
                .ghost()
                .icon_only()
                .on_press(Bili::toggle_mute)
                .tooltip(Tooltip::new(tr!("bilibili.player.mute")).shortcut(crate::keys::Shortcut::Mute.chord()));
            slider(if player.is_muted() { 0.0 } else { player.volume() })
                .range(0.0..=1.0)
                .on_change(|bili: &mut Bili, volume: f32| bili.set_volume(volume))
                .width(VOLUME_WIDTH);
            time;
            spacer().grow(1.0);
            button(glyph(if danmaku_shown { MaterialSymbol::SUBTITLES } else { MaterialSymbol::SUBTITLES_OFF }))
                .ghost()
                .icon_only()
                .on_press(Bili::toggle_danmaku)
                .tooltip(Tooltip::new(tr!("bilibili.player.danmaku")).shortcut(crate::keys::Shortcut::Danmaku.chord()));
            danmaku_menu(bili);
            if !live {
                settings_menu(bili, player);
            }
            button(glyph(screen_symbol))
                .ghost()
                .icon_only()
                .on_press(Bili::toggle_fullscreen)
                .tooltip(Tooltip::new(tr!("bilibili.player.fullscreen")).shortcut(crate::keys::Shortcut::Fullscreen.chord()));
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

fn steps<T: Copy + PartialEq + 'static>(
    values: &'static [T],
    chosen: usize,
    label: fn(T) -> String,
    apply: fn(&mut crate::preferences::DanmakuChoices, usize),
) -> Vec<MenuItem> {
    values
        .iter()
        .enumerate()
        .map(|(index, value)| {
            menu_item(label(*value))
                .selected(index == chosen)
                .on_press(move |bili: &mut Bili| {
                    bili.change_preferences(|choices| apply(&mut choices.danmaku, index))
                })
        })
        .collect()
}

fn danmaku_menu(bili: &Bili) -> impl View {
    let choices = bili.preferences.choices.danmaku.clone();
    menu_button(glyph(MaterialSymbol::TUNE), move || {
        let toggle = |label: Label, on: bool, flip: fn(&mut crate::preferences::DanmakuChoices)| {
            menu_item(label)
                .selected(on)
                .on_press(move |bili: &mut Bili| {
                    bili.change_preferences(|choices| flip(&mut choices.danmaku))
                })
        };
        let weights: Vec<MenuItem> = [0u8, 3, 5, 7, 9]
            .into_iter()
            .map(|weight| {
                let label = match weight {
                    0 => tr!("bilibili.danmaku.filter-off"),
                    weight => tr!("bilibili.danmaku.filter-level", level = i64::from(weight)),
                };
                menu_item(label)
                    .selected(choices.least_weight == weight)
                    .on_press(move |bili: &mut Bili| {
                        bili.change_preferences(|choices| choices.danmaku.least_weight = weight)
                    })
            })
            .collect();
        vec![
            toggle(tr!("bilibili.danmaku.scroll"), choices.scroll, |choices| {
                choices.scroll = !choices.scroll
            }),
            toggle(tr!("bilibili.danmaku.top"), choices.top, |choices| {
                choices.top = !choices.top
            }),
            toggle(tr!("bilibili.danmaku.bottom"), choices.bottom, |choices| {
                choices.bottom = !choices.bottom
            }),
            toggle(
                tr!("bilibili.danmaku.colored"),
                choices.colored,
                |choices| choices.colored = !choices.colored,
            ),
            toggle(
                tr!("bilibili.danmaku.overlap"),
                choices.overlap,
                |choices| choices.overlap = !choices.overlap,
            ),
            menu_separator(),
            menu_item(tr!("bilibili.danmaku.area")).items(steps(
                &AREAS,
                choices.area,
                |area| format!("{:.0}%", area * 100.0),
                |choices, index| choices.area = index,
            )),
            menu_item(tr!("bilibili.danmaku.speed")).items(steps(
                &SPEEDS,
                choices.speed,
                |seconds| tr!("bilibili.danmaku.seconds", count = seconds as i64).to_string(),
                |choices, index| choices.speed = index,
            )),
            menu_item(tr!("bilibili.danmaku.size")).items(steps(
                &SCALES,
                choices.scale,
                |scale| format!("{:.0}%", scale * 100.0),
                |choices, index| choices.scale = index,
            )),
            menu_item(tr!("bilibili.danmaku.opacity")).items(steps(
                &OPACITIES,
                choices.opacity,
                |opacity| format!("{:.0}%", opacity * 100.0),
                |choices, index| choices.opacity = index,
            )),
            menu_item(tr!("bilibili.danmaku.filter")).items(weights),
        ]
    })
    .ghost()
    .icon_only()
    .indicator(false)
    .tooltip(tr!("bilibili.danmaku.settings"))
}

fn settings_menu(bili: &Bili, player: &Player) -> impl View {
    let tiers = player.tiers();
    let playing = player.playing_tier(&bili.preferences);
    let ceiling = player.ceiling;
    let locked: Vec<(u32, bilibili_api::Locked)> = player
        .info
        .as_ref()
        .map(|info| {
            info.qualities
                .iter()
                .filter_map(|quality| Some((quality.qn, quality.locked?)))
                .collect()
        })
        .unwrap_or_default();
    let codec = bili.preferences.choices.codec;
    let autoplay = bili.preferences.choices.autoplay;
    let tracks = player.tracks.clone();
    let shown = player.shown.as_ref().map(|(track, _)| track.url.clone());
    menu_button(glyph(MaterialSymbol::SETTINGS), move || {
        let mut items = Vec::new();
        items.push(
            menu_item(tr!("bilibili.player.autoplay"))
                .icon(MaterialSymbol::AUTOPLAY)
                .selected(autoplay)
                .on_press(|bili: &mut Bili| {
                    bili.change_preferences(|choices| choices.autoplay = !choices.autoplay)
                }),
        );
        let mut quality = vec![
            menu_item(match playing.filter(|_| ceiling.is_none()) {
                Some(tier) => tr!(
                    "bilibili.player.quality-auto-at",
                    tier = bilibili_api::Quality::label(tier)
                ),
                None => tr!("bilibili.player.quality-auto"),
            })
            .selected(ceiling.is_none())
            .on_press(|bili: &mut Bili| bili.set_ceiling(None)),
        ];
        quality.extend(tiers.iter().map(|tier| {
            let tier = *tier;
            menu_item(bilibili_api::Quality::label(tier))
                .selected(ceiling == Some(tier))
                .on_press(move |bili: &mut Bili| bili.set_ceiling(Some(tier)))
        }));
        quality.extend(locked.iter().map(|(qn, lock)| {
            let reason = match lock {
                bilibili_api::Locked::SignIn => tr!("bilibili.player.needs-sign-in"),
                bilibili_api::Locked::Premium => tr!("bilibili.player.needs-premium"),
            };
            menu_item(format!(
                "{} · {}",
                bilibili_api::Quality::label(*qn),
                reason
            ))
            .enabled(false)
        }));
        items.push(
            menu_item(match playing {
                Some(tier) => tr!(
                    "bilibili.player.quality-now",
                    tier = bilibili_api::Quality::label(tier)
                ),
                None => tr!("bilibili.player.quality"),
            })
            .icon(MaterialSymbol::HIGH_QUALITY)
            .items(quality),
        );
        items.push(
            menu_item(tr!("bilibili.player.codec"))
                .icon(MaterialSymbol::MEMORY)
                .items(
                    CodecChoice::ALL
                        .iter()
                        .map(|choice| {
                            let choice = *choice;
                            let label = match choice {
                                CodecChoice::Compatible => tr!("bilibili.player.codec-compatible"),
                                CodecChoice::Efficient => tr!("bilibili.player.codec-efficient"),
                                CodecChoice::Newest => tr!("bilibili.player.codec-newest"),
                            };
                            menu_item(label)
                                .selected(codec == choice)
                                .on_press(move |bili: &mut Bili| bili.set_codec(choice))
                        })
                        .collect::<Vec<_>>(),
                ),
        );
        if !tracks.is_empty() {
            let mut subtitles = vec![
                menu_item(tr!("bilibili.player.subtitles-off"))
                    .selected(shown.is_none())
                    .on_press(|bili: &mut Bili| bili.show_subtitle(None)),
            ];
            subtitles.extend(tracks.iter().map(|track| {
                let chosen = track.clone();
                let name = match track.automatic {
                    true => tr!("bilibili.player.automatic", name = track.name.as_str()),
                    false => Label::from(track.name.clone()),
                };
                menu_item(name)
                    .selected(shown.as_deref() == Some(track.url.as_str()))
                    .on_press(move |bili: &mut Bili| bili.show_subtitle(Some(chosen.clone())))
            }));
            items.push(
                menu_item(tr!("bilibili.player.subtitles"))
                    .icon(MaterialSymbol::CLOSED_CAPTION)
                    .items(subtitles),
            );
        }
        items
    })
    .ghost()
    .icon_only()
    .indicator(false)
    .tooltip(tr!("bilibili.player.settings"))
}
