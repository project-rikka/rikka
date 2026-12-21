use std::mem::discriminant;

use rikka_format::{format_duration, percent};
use rikka_session::agents::Board;
use rikka_sound::Tap;
use rikka_theme::{Corner, Palette};
use rikka_types::Color;
use rikka_ui::{
    Align, Axis, Counting, Element, Length, MaterialSymbol, Space, Styled, TextStyled, View,
    motion, palette, text,
};
use rikka_widgets::{column, container, icon, row, spacer};
use shell_feeds::{art, cover, waveform};
use shell_kit::taskbar::DEPTH;

use crate::axis;
use crate::glide::{glide, grows, settles};
use crate::island::cover_transition::{CoverFrame, CoverTarget};
use crate::island::face::{self, Face, face};
use crate::island::live::{self, Live};
use crate::island::notice::{Tone, sensor_symbol, sensor_tone};
use crate::island::pill::{self, bubble, pill};
use crate::island::readout;
use crate::island::state::Island;

const BUBBLES: usize = 2;
const MARK: f32 = 16.0;
const ART: f32 = 20.0;
const WAVE_BARS: usize = 5;
const WAVE_HEIGHT: f32 = 14.0;
const TITLE: f32 = 220.0;
const TEXT_INSET: f32 = 12.0;
const SPACING: Space = Space::SNUG;

const PILL: &str = "island.pill";
const MIRROR: &str = "island.mirror";
const BUBBLE: &str = "island.bubble";
const AGENTS: &str = "island.agents";

const COVER: CoverFrame = CoverFrame::new(ART, 6.0);

fn lead_inset(lead: Option<&Live>) -> f32 {
    match lead {
        Some(Live::Media(_)) => (pill::HEIGHT - ART) / 2.0,
        Some(_) => (pill::HEIGHT - MARK) / 2.0,
        None => TEXT_INSET,
    }
}

fn trail_inset(lead: Option<&Live>) -> f32 {
    match lead {
        Some(Live::Media(_)) => (pill::HEIGHT - WAVE_HEIGHT) / 2.0,
        Some(Live::Sensor { .. }) => (pill::HEIGHT - MARK) / 2.0,
        Some(_) | None => TEXT_INSET,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Middle {
    Title,
    Time,
    Date,
}

fn title(lead: Option<&Live>) -> Option<String> {
    match lead {
        Some(Live::Media(player)) => Some(live::title(player)),
        _ => None,
    }
}

impl Middle {
    fn of(lead: Option<&Live>) -> Middle {
        match lead {
            Some(Live::Media(_)) => Middle::Title,
            Some(_) => Middle::Time,
            None => Middle::Date,
        }
    }
}

pub(crate) fn compact(island: &Island, live_activities: &[Live], shown: bool) -> Face {
    let axis = island.dock().axis();
    let lead = live_activities.first();
    let (before, after) = match island.readout() {
        Some(_) => readout::insets(axis),
        None => (lead_inset(lead), trail_inset(lead)),
    };
    let main = pill(
        content(island, lead, axis),
        axis::inset(axis, before, after),
        axis,
    );
    let main = container(main)
        .on_hover(Island::hover_face)
        .build()
        .keyed(PILL);
    let bubbles: Vec<Element> = live_activities
        .iter()
        .skip(1)
        .take(BUBBLES)
        .map(|live| {
            glide(
                axis,
                container(bubble(live_bubble(live), axis)).on_hover(Island::hover_face),
                grows(),
                (BUBBLE, discriminant(live)),
            )
        })
        .collect();
    let children = mirror(bubbles.len())
        .map(|length| {
            let size = axis::size(axis, length, 0.0);
            spacer()
                .width(size.width)
                .height(size.height)
                .grow(0.0)
                .build()
                .keyed(MIRROR)
        })
        .into_iter()
        .chain(std::iter::once(main))
        .chain(bubbles)
        .collect();
    face(children, shown, axis)
}

fn content(island: &Island, lead: Option<&Live>, axis: Axis) -> Element {
    if let Some(shown) = island.readout() {
        return readout::line(island, shown, axis);
    }
    let leading = lead.map(|live| {
        glide(
            axis,
            container(leading(live)).padding(axis::inset(axis, 0.0, SPACING.px())),
            grows(),
            (Side::Lead, discriminant(live)),
        )
    });
    let middle = middle(island, lead, axis)
        .map(|middle| glide(axis, middle, settles(), (Middle::of(lead), title(lead))));
    let trailing = lead.and_then(|live| {
        let trail = trailing(live, island, island.tap(), axis)?;
        Some(glide(
            axis,
            container(trail).padding(axis::inset(axis, SPACING.px(), 0.0)),
            grows(),
            (Side::Trail, discriminant(live)),
        ))
    });
    axis::line(axis, leading)
        .extend(middle)
        .extend(trailing)
        .align_items(Align::Center)
        .build()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Side {
    Lead,
    Trail,
}

fn mirror(bubbles: usize) -> Option<f32> {
    (bubbles > 0).then(|| bubbles as f32 * pill::HEIGHT + (bubbles - 1) as f32 * face::GAP.px())
}

#[must_use]
pub(crate) fn cover_target(island: &Island, live_activities: &[Live]) -> Option<CoverTarget> {
    let Some(Live::Media(player)) = live_activities.first() else {
        return None;
    };
    let bubbles = live_activities.len().saturating_sub(1).min(BUBBLES);
    let before = mirror(bubbles).map_or(0.0, |length| length + face::GAP.px());
    let inset = lead_inset(live_activities.first());
    let axis = island.dock().axis();
    let frame = COVER.inset(axis.point(before + inset, (DEPTH - ART) / 2.0));
    Some(CoverTarget::new(frame, cover(player.track.as_ref())))
}

fn middle(island: &Island, lead: Option<&Live>, axis: Axis) -> Option<Element> {
    let clock = island.clock();
    match (lead, axis) {
        (Some(Live::Media(_)), Axis::Vertical) => None,
        (_, Axis::Vertical) => Some(
            column! {
                text(clock.hour()).label().no_wrap().odometer(Counting::Up);
                text(clock.minute()).label().no_wrap().odometer(Counting::Up);
            }
            .align_items(Align::Center)
            .build(),
        ),
        (Some(Live::Media(player)), Axis::Horizontal) => Some(
            text(live::title(player))
                .label()
                .no_wrap()
                .max_width(Length::px(TITLE))
                .build(),
        ),
        (Some(_), Axis::Horizontal) => Some(
            text(clock.time())
                .label()
                .no_wrap()
                .odometer(Counting::Up)
                .build(),
        ),
        (None, Axis::Horizontal) => Some(
            row! {
                text(clock.date()).label().no_wrap();
                text(clock.time()).label().no_wrap().odometer(Counting::Up);
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .build(),
        ),
    }
}

fn leading(live: &Live) -> Element {
    let palette = palette();
    match live {
        Live::Media(_) => COVER.seat().build(),
        Live::Recording(_) => mark(MaterialSymbol::FIBER_MANUAL_RECORD, palette.danger),
        Live::Sensor { sensor, .. } => mark(
            MaterialSymbol::FIBER_MANUAL_RECORD,
            tinted(sensor_tone(*sensor), palette),
        ),
        Live::LowBattery { .. } => mark(MaterialSymbol::BATTERY_ALERT, palette.danger),
        Live::Charging { .. } => mark(MaterialSymbol::BOLT, palette.success),
        Live::Agents(board) => agents_mark(board, palette),
    }
}

fn agents_mark(board: &Board, palette: Palette) -> Element {
    let asks = live::asks(board);
    let shown = match asks {
        true => mark(MaterialSymbol::HELP, palette.warning),
        false => mark(MaterialSymbol::AUTO_AWESOME, palette.accent),
    };
    motion::swap((AGENTS, asks), shown)
}

fn trailing(live: &Live, island: &Island, tap: Option<Tap>, axis: Axis) -> Option<Element> {
    let palette = palette();
    match (live, axis) {
        (Live::Media(_), _) => Some(
            waveform(tap, WAVE_BARS, WAVE_HEIGHT)
                .color(palette.accent)
                .build(),
        ),
        (Live::Sensor { sensor, .. }, _) => Some(mark(sensor_symbol(*sensor), palette.text_muted)),
        (
            Live::Recording(_) | Live::LowBattery { .. } | Live::Charging { .. } | Live::Agents(_),
            Axis::Vertical,
        ) => None,
        (Live::Agents(board), Axis::Horizontal) => (board.agents.len() > 1).then(|| {
            text(board.agents.len().to_string())
                .label()
                .tabular()
                .odometer(Counting::Up)
                .no_wrap()
                .build()
        }),
        (Live::Recording(_), Axis::Horizontal) => Some(
            text(format_duration(island.elapsed()))
                .label()
                .color(palette.danger)
                .no_wrap()
                .build(),
        ),
        (Live::LowBattery { charge }, Axis::Horizontal) => Some(
            text(percent(*charge))
                .label()
                .color(palette.danger)
                .no_wrap()
                .build(),
        ),
        (Live::Charging { charge, .. }, Axis::Horizontal) => {
            Some(text(percent(*charge)).label().no_wrap().build())
        }
    }
}

fn live_bubble(live: &Live) -> Element {
    let palette = palette();
    match live {
        Live::Media(player) => art(player.track.as_ref(), ART, Corner::Item),
        Live::Recording(_) => mark(MaterialSymbol::FIBER_MANUAL_RECORD, palette.danger),
        Live::Sensor { sensor, .. } => mark(
            sensor_symbol(*sensor),
            tinted(sensor_tone(*sensor), palette),
        ),
        Live::LowBattery { .. } => mark(MaterialSymbol::BATTERY_ALERT, palette.danger),
        Live::Charging { .. } => mark(MaterialSymbol::BOLT, palette.success),
        Live::Agents(board) => agents_mark(board, palette),
    }
}

fn mark(symbol: MaterialSymbol, color: Color) -> Element {
    icon(symbol)
        .extent(Length::px(MARK))
        .filled()
        .color(color)
        .build()
}

pub(crate) fn tinted(tone: Tone, palette: Palette) -> Color {
    match tone {
        Tone::Plain => palette.text,
        Tone::Good => palette.success,
        Tone::Warning => palette.warning,
        Tone::Danger => palette.danger,
    }
}
