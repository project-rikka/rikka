use std::hash::Hash;

use rikka_mpris::Player;
use rikka_ui::{
    Align, Axis, Counting, Element, Length, MaterialSymbol, Styled, TextStyled, View, palette,
    text, tr,
};
use rikka_widgets::{container, icon};
use shell_feeds::osd::{Gauge, Readout, Transport};
use shell_feeds::{percent, symbols};

use crate::axis;
use crate::glide::{glide, grows};
use crate::island::level::level;
use crate::island::live;
use crate::island::pill;
use crate::island::state::{Island, Reading};

const MARK: f32 = 16.0;
const MARK_INSET: f32 = (pill::HEIGHT - MARK) / 2.0;
const TEXT_INSET: f32 = 12.0;
const PERCENT: f32 = 38.0;
const TITLE: f32 = 200.0;

const READOUT: &str = "island.readout";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Piece {
    Mark,
    Level,
    Value,
    Words,
}

pub(super) fn insets(axis: Axis) -> (f32, f32) {
    match axis {
        Axis::Horizontal => (MARK_INSET, TEXT_INSET),
        Axis::Vertical => (MARK_INSET, MARK_INSET),
    }
}

pub(super) fn line(island: &Island, readout: &Readout, axis: Axis, list: Element) -> Element {
    let pieces = match readout {
        Readout::Gauge(Gauge::Microphone) => microphone(island, axis),
        Readout::Gauge(gauge) => gauged(island, gauge, axis),
        Readout::Transport(transport) => transported(island, *transport, axis),
    };
    container(
        axis::line(axis, pieces)
            .push(list)
            .align_items(Align::Center),
    )
    .on_hover(Island::hover_readout)
    .build()
}

fn gauged(island: &Island, gauge: &Gauge, axis: Axis) -> Vec<Element> {
    let Some(Reading { fraction, muted }) = island.reading(gauge) else {
        return vec![piece(
            axis,
            Piece::Mark,
            gauge,
            mark(symbol(gauge, 0.0, true), true),
        )];
    };
    let track = level(fraction, axis).muted(muted).on_change(Island::adjust);
    let mut pieces = vec![
        piece(
            axis,
            Piece::Mark,
            gauge,
            mark(symbol(gauge, fraction, muted), muted),
        ),
        piece(axis, Piece::Level, gauge, track),
    ];
    if axis == Axis::Horizontal {
        let value = text(percent(fraction))
            .label()
            .no_wrap()
            .odometer(Counting::Value(f64::from(fraction) * 100.0))
            .color(match muted {
                true => palette().text_muted,
                false => palette().text,
            });
        let value = container(value)
            .align_x(Align::End)
            .width(Length::px(PERCENT))
            .shrink(0.0);
        pieces.push(piece(axis, Piece::Value, gauge, value));
    }
    pieces
}

fn microphone(island: &Island, axis: Axis) -> Vec<Element> {
    let gauge = &Gauge::Microphone;
    let muted = island.reading(gauge).is_none_or(|reading| reading.muted);
    let symbol = match muted {
        true => MaterialSymbol::MIC_OFF,
        false => MaterialSymbol::MIC,
    };
    let color = match muted {
        true => palette().warning,
        false => palette().text,
    };
    let mut pieces = vec![piece(
        axis,
        Piece::Mark,
        gauge,
        icon(symbol).extent(Length::px(MARK)).filled().color(color),
    )];
    if axis == Axis::Horizontal {
        let words = match muted {
            true => tr!("shell.island.microphone-muted"),
            false => tr!("shell.island.microphone-live"),
        };
        pieces.push(piece(
            axis,
            Piece::Words,
            (gauge, muted),
            text(words).label().no_wrap(),
        ));
    }
    pieces
}

fn transported(island: &Island, transport: Transport, axis: Axis) -> Vec<Element> {
    let player = island.player();
    let symbol = transport_symbol(transport, player);
    let mut pieces = vec![piece(
        axis,
        Piece::Mark,
        transport,
        icon(symbol)
            .extent(Length::px(MARK))
            .filled()
            .color(palette().text),
    )];
    if axis == Axis::Horizontal
        && let Some(player) = player
    {
        let title = live::title(player);
        pieces.push(piece(
            axis,
            Piece::Words,
            (transport, title.clone()),
            text(title).label().no_wrap().max_width(Length::px(TITLE)),
        ));
    }
    pieces
}

fn piece(axis: Axis, piece: Piece, subject: impl Hash, child: impl View) -> Element {
    glide(axis, child, grows(), (READOUT, piece, subject))
}

fn mark(symbol: MaterialSymbol, muted: bool) -> impl View {
    icon(symbol)
        .extent(Length::px(MARK))
        .filled()
        .color(match muted {
            true => palette().text_muted,
            false => palette().text,
        })
}

fn symbol(gauge: &Gauge, fraction: f32, muted: bool) -> MaterialSymbol {
    match gauge {
        Gauge::Volume => symbols::loudness(fraction, muted),
        Gauge::Microphone if muted => MaterialSymbol::MIC_OFF,
        Gauge::Microphone => MaterialSymbol::MIC,
        Gauge::Brightness(_) if fraction < 0.34 => MaterialSymbol::BRIGHTNESS_LOW,
        Gauge::Brightness(_) if fraction < 0.67 => MaterialSymbol::BRIGHTNESS_MEDIUM,
        Gauge::Brightness(_) => MaterialSymbol::BRIGHTNESS_HIGH,
        Gauge::KeyboardLight if fraction < 0.5 => MaterialSymbol::BACKLIGHT_LOW,
        Gauge::KeyboardLight => MaterialSymbol::BACKLIGHT_HIGH,
    }
}

fn transport_symbol(transport: Transport, player: Option<&Player>) -> MaterialSymbol {
    match transport {
        Transport::PlayPause if player.is_some_and(Player::is_playing) => {
            MaterialSymbol::PLAY_ARROW
        }
        Transport::PlayPause | Transport::Pause => MaterialSymbol::PAUSE,
        Transport::Stop => MaterialSymbol::STOP,
        Transport::Next => MaterialSymbol::SKIP_NEXT,
        Transport::Previous => MaterialSymbol::SKIP_PREVIOUS,
        Transport::Forward => MaterialSymbol::FAST_FORWARD,
        Transport::Backward => MaterialSymbol::FAST_REWIND,
    }
}
