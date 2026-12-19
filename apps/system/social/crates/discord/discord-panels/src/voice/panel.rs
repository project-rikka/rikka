use discord_core::Privacy;
use discord_hub::chat::Chat;
use discord_hub::screen::Phase as Showing;
use discord_hub::voice::Phase;
use discord_parts::widgets::live_badge;
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::screen;

pub fn view(chat: &Chat) -> Collapsible {
    collapsible(shown(chat)).fill_width()
}

pub fn strip(chat: &Chat) -> Option<Element> {
    let calls = chat.calls();
    let seat = calls.seat()?;
    let linked = chat.linked(&seat.key);
    let place = match linked.and_then(|linked| Some((linked, linked.channel(&seat.channel)?))) {
        Some((linked, channel)) => format!(
            "{} · {}",
            linked.channel_title(channel),
            linked.account().name
        ),
        None => seat.channel.to_string(),
    };
    let tint = match calls.phase() {
        Phase::Live => palette().success,
        Phase::Connecting | Phase::Joining => palette().warning,
    };
    let muted = chat.muted();
    let deafened = chat.deafened();
    Some(
        row! {
            icon(MaterialSymbol::SIGNAL_CELLULAR_ALT).extent(Length::px(18.0)).color(tint);
            text(place).label().medium().no_wrap().max_width(Length::px(STRIP_PLACE));
            button(icon(match muted {
                true => MaterialSymbol::MIC_OFF,
                false => MaterialSymbol::MIC,
            }).extent(Length::px(18.0)))
                .ghost()
                .icon_only()
                .small()
                .focusless()
                .on_press(Chat::toggle_mute)
                .tooltip(tr!("discord.voice.mute"));
            button(icon(match deafened {
                true => MaterialSymbol::HEADSET_OFF,
                false => MaterialSymbol::HEADPHONES,
            }).extent(Length::px(18.0)))
                .ghost()
                .icon_only()
                .small()
                .focusless()
                .on_press(Chat::toggle_deafen)
                .tooltip(tr!("discord.voice.deafen"));
            button(icon(MaterialSymbol::CALL_END).extent(Length::px(18.0)).color(palette().danger))
                .ghost()
                .icon_only()
                .small()
                .focusless()
                .on_press(|chat: &mut Chat| chat.leave_voice())
                .tooltip(tr!("discord.voice.leave"));
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center)
        .build()
        .keyed("discord-call-strip"),
    )
}

const STRIP_PLACE: f32 = 240.0;

fn shown(chat: &Chat) -> Option<Element> {
    let calls = chat.calls();
    let seat = calls.seat()?;
    let linked = chat.linked(&seat.key);
    let channel = linked.and_then(|linked| linked.channel(&seat.channel));
    let place = match (linked, channel) {
        (Some(linked), Some(channel)) => {
            let title = linked.channel_title(channel);
            let space = channel
                .space
                .as_ref()
                .and_then(|space| linked.space(space))
                .map(|space| space.name.clone());
            let account = (chat.current_key() != Some(seat.key.as_str()))
                .then(|| linked.account().name.clone());
            [Some(title), space, account]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" / ")
        }
        _ => seat.channel.to_string(),
    };
    let (caption, tint) = match calls.phase() {
        Phase::Live => (tr!("discord.voice.connected"), palette().success),
        Phase::Connecting => (tr!("discord.voice.connecting"), palette().warning),
        Phase::Joining => (tr!("discord.voice.joining"), palette().warning),
    };
    let latency = calls
        .latency()
        .map(|latency| tr!("discord.voice.latency", ms = latency.as_millis() as i64));
    let code = match calls.privacy() {
        Some(Privacy::EndToEnd { code }) => Some(code.clone()),
        _ => None,
    };
    let live = calls.phase() == Phase::Live;
    let connected = row! {
        column! {
            row! {
                icon(MaterialSymbol::SIGNAL_CELLULAR_ALT).extent(Length::px(16.0)).color(tint);
                motion::swap(caption.as_str().to_owned(), text(caption).label().semibold().no_wrap().color(tint));
                if let Some(latency) = latency {
                    motion::swap("latency", text(latency).caption().muted().no_wrap());
                }
            }
            .gap(Space::TIGHT)
            .align_items(Align::Center);
            row! {
                if let Some(code) = code {
                    motion::mark("lock", lock(code));
                }
                text(place).caption().muted().no_wrap().grow(1.0).min_width(0.0);
            }
            .gap(Space::TIGHT)
            .align_items(Align::Center)
            .fill_width();
        }
        .gap(Space::HAIR)
        .grow(1.0)
        .min_width(0.0);
        button(icon(MaterialSymbol::CALL_END).extent(Length::px(20.0)).color(palette().danger))
            .ghost()
            .icon_only()
            .small()
            .focusless()
            .on_press(|chat: &mut Chat| chat.leave_voice());
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .fill_width();
    let more = live.then(|| {
        column! {
            screen_row(chat);
            collapsible(streams_row(chat)).fill_width();
        }
        .gap(Space::SNUG)
        .fill_width()
    });
    Some(
        container(
            column! {
                connected;
                collapsible(more).fill_width();
            }
            .gap(Space::SNUG)
            .fill_width(),
        )
        .padding(Inset::xy(Space::NORMAL, Space::SNUG))
        .background(palette().surface)
        .fill_width()
        .any(),
    )
}

fn screen_row(chat: &Chat) -> Element {
    let screens = chat.screens();
    let sharing = screens.sharing();
    let live = sharing.is_some_and(|sharing| sharing.phase == Showing::Live);
    let paused = sharing.is_some_and(|sharing| sharing.paused);
    let showable = (live || screens.viewing().is_some()) && !screens.stage_shown();
    let share = match sharing {
        Some(_) => wide(
            MaterialSymbol::STOP_SCREEN_SHARE,
            tr!("discord.screen.stop"),
            palette().danger,
        )
        .on_press(|chat: &mut Chat| chat.stop_sharing()),
        None => wide(
            MaterialSymbol::SCREEN_SHARE,
            tr!("discord.screen.screen"),
            palette().text,
        )
        .on_press(|chat: &mut Chat| chat.open_go_live()),
    };
    row! {
        share.build().keyed(screen::golive::MARK);
        if live {
            motion::swap(
                "pause",
                button(
                    icon(match paused {
                        true => MaterialSymbol::PLAY_ARROW,
                        false => MaterialSymbol::PAUSE,
                    })
                    .extent(Length::px(18.0)),
                )
                .ghost()
                .icon_only()
                .small()
                .focusless()
                .on_press(move |chat: &mut Chat| chat.pause_sharing(!paused)),
            );
        }
        if showable {
            motion::swap(
                "stage",
                button(icon(MaterialSymbol::TV).extent(Length::px(18.0)))
                    .ghost()
                    .icon_only()
                    .small()
                    .focusless()
                    .on_press(|chat: &mut Chat| chat.show_stage(true)),
            );
        }
        if let Some(sharing) = sharing {
            spacer().grow(1.0);
            match sharing.phase {
                Showing::Live => motion::swap(
                    "live",
                    row! {
                        live_badge();
                        text(sharing.viewers.len().to_string())
                            .caption()
                            .muted()
                            .no_wrap()
                            .odometer(Counting::Value(sharing.viewers.len() as f64));
                    }
                    .gap(Space::TIGHT)
                    .align_items(Align::Center),
                ),
                Showing::Choosing | Showing::Starting => motion::swap("starting", spinner()),
            };
        }
    }
    .gap(Space::TIGHT)
    .align_items(Align::Center)
    .fill_width()
    .any()
}

fn streams_row(chat: &Chat) -> Option<Element> {
    let seat = chat.calls().seat()?;
    let linked = chat.linked(&seat.key)?;
    let watched = chat.screens().viewing().map(|viewing| viewing.key);
    let shown: Vec<Element> = linked
        .voice_in(&seat.channel)
        .into_iter()
        .filter(|state| !linked.is_me(&state.user))
        .filter_map(|state| {
            let key = state.stream()?;
            let name = linked
                .name_of(state.space.as_ref(), &state.user)
                .unwrap_or_else(|| state.user.to_string());
            let account = seat.key.clone();
            let tint = match watched == Some(key) {
                true => palette().accent,
                false => palette().text,
            };
            Some(motion::mark(
                name.clone(),
                wide(MaterialSymbol::TV, name.into(), tint)
                    .on_press(move |chat: &mut Chat| chat.watch_stream(&account, key)),
            ))
        })
        .collect();
    (!shown.is_empty()).then(|| {
        row_of(shown)
            .gap(Space::TIGHT)
            .wrap_items()
            .fill_width()
            .any()
    })
}

fn wide(symbol: MaterialSymbol, label: Label, tint: Color) -> Button {
    button(
        row! {
            icon(symbol).extent(Length::px(18.0)).color(tint);
            text(label).label().no_wrap().color(tint);
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center),
    )
    .ghost()
    .small()
    .focusless()
}

fn lock(code: Option<String>) -> Element {
    let caption = match &code {
        Some(code) => tr!("discord.voice.privacy-code", code = code.as_str()),
        None => tr!("discord.voice.end-to-end"),
    };
    container(
        icon(MaterialSymbol::ENHANCED_ENCRYPTION)
            .extent(Length::px(14.0))
            .color(palette().success),
    )
    .tooltip(caption)
}
