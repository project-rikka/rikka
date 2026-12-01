use rikka_ui::{
    Align, Axis, Element, Family, Label, Length, Space, Styled, Text, TextAlign, TextRun,
    TextStyled, View, Weight, palette, text, text_width,
};
use rikka_widgets::{gauge, row};
use shell_feeds::vitals::{RECEIVE, SEND};

use crate::axis;
use crate::indicators::meters::Meter;
use crate::indicators::meters::reading::Reading;

const GAUGE: f32 = 20.0;
const FIGURES: f32 = 12.5;
const STACKED: f32 = 9.5;
const GAP: f32 = 5.0;
const PERCENT_ROOM: &str = "00%";
const TEMPERATURE_ROOM: &str = "00°C";
const RATE_ROOM: &str = "000K";

#[must_use]
pub(super) fn view(meter: Meter, reading: &Reading, axis: Axis) -> Element {
    match reading {
        Reading::Level { level, value, tone } => {
            let dial = gauge(*level)
                .extent(Length::px(GAUGE))
                .color(tone.color())
                .symbol(meter.symbol())
                .build();
            let room = match meter {
                Meter::Temperature => TEMPERATURE_ROOM,
                _ => PERCENT_ROOM,
            };
            line(
                axis,
                [dial, figures(value.as_str(), Some(room), axis).build()],
            )
        }
        Reading::Rates { receive, send } => line(
            axis,
            [
                rate(RECEIVE, receive, axis).build(),
                rate(SEND, send, axis).build(),
            ],
        ),
    }
}

fn line(axis: Axis, parts: [Element; 2]) -> Element {
    let gap = match axis {
        Axis::Horizontal => GAP,
        Axis::Vertical => Space::HAIR.px(),
    };
    axis::line(axis, parts)
        .gap(gap)
        .align_items(Align::Center)
        .build()
}

fn rate(arrow: char, value: &str, axis: Axis) -> impl View {
    row! {
        figures(arrow.to_string(), None, axis).color(palette().accent);
        figures(value, Some(RATE_ROOM), axis);
    }
    .align_items(Align::Center)
}

fn figures(value: impl Into<Label>, room: Option<&str>, axis: Axis) -> Text {
    let shown = |size: f32| {
        text(value)
            .text_size(size)
            .family(Family::Monospace)
            .medium()
            .no_wrap()
    };
    match (axis, room) {
        (Axis::Horizontal, Some(room)) => shown(FIGURES)
            .align(TextAlign::End)
            .min_width(Length::px(reserved(room))),
        (Axis::Horizontal, None) => shown(FIGURES),
        (Axis::Vertical, _) => shown(STACKED).align(TextAlign::Center),
    }
}

fn reserved(room: &str) -> f32 {
    let run = TextRun::new(room, FIGURES)
        .family(Family::Monospace)
        .weight(Weight::MEDIUM);
    text_width(&run).ceil()
}
