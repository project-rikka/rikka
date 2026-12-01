use rikka_ui::{Align, Axis, Element, Space, TextStyled, View, motion, text};
use rikka_weather::{Now, TemperatureUnit};
use shell_feeds::{degrees, sky, symbol};

use crate::axis;

const SKY: f32 = 19.0;
const FIGURES: f32 = 13.0;
const STACKED: f32 = 10.0;
const GAP: f32 = 5.0;

#[must_use]
pub(super) fn view(now: &Now, unit: TemperatureUnit, axis: Axis) -> Element {
    let shown = degrees(now.temperature, unit);
    let (size, gap) = match axis {
        Axis::Horizontal => (FIGURES, GAP),
        Axis::Vertical => (STACKED, Space::HAIR.px()),
    };
    let temperature = motion::roll(
        shown.clone(),
        text(shown).text_size(size).medium().no_wrap(),
    );
    axis::line(
        axis,
        [sky(symbol(now.condition, now.daytime), SKY), temperature],
    )
    .gap(gap)
    .align_items(Align::Center)
    .build()
}
