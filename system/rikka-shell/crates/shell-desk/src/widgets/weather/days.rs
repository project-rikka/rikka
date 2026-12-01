use std::time::SystemTime;

use rikka_ui::{
    Align, Element, Length, Space, Styled, TextAlign, TextStyled, View, palette, text, tr,
};
use rikka_weather::Day;
use rikka_widgets::{column_of, row};
use shell_feeds::marks::span;
use shell_feeds::{NameLength, TemperatureRange, sky, symbol, weekday};

use crate::widgets::kit::rolled;
use crate::widgets::weather::parts::{WeatherView, chance};

const NAME: f32 = 46.0;
const CHANCE: f32 = 30.0;
const DEGREES: f32 = 32.0;
const SKY: f32 = 16.0;
const BAR: f32 = 4.0;

#[must_use]
pub(crate) fn days(forecast_view: &WeatherView<'_>, shown: usize) -> Element {
    let report = forecast_view.report;
    let days: Vec<&Day> = report
        .days_from(SystemTime::now())
        .iter()
        .take(shown)
        .collect();
    let current = forecast_view.now().temperature;
    let range = TemperatureRange::spanning(days.iter().copied(), current);
    let now = range.fraction(current);
    column_of(days.into_iter().enumerate().map(|(index, day)| {
        let name = match index {
            0 => tr!("shell.desk.widget.weather.today"),
            _ => weekday(day.date.weekday(), NameLength::Short),
        };
        let bar = span(
            range.fraction(day.low),
            range.fraction(day.high),
            palette().accent,
        );
        let bar = match index {
            0 => bar.marked(now),
            _ => bar,
        };
        row! {
            text(name).label().no_wrap().width(Length::px(NAME));
            sky(symbol(day.condition, true), SKY);
            chance(day.precipitation_chance)
                .align(TextAlign::End)
                .width(Length::px(CHANCE));
            rolled(forecast_view.degrees(day.low), |low| {
                low.label()
                    .muted()
                    .align(TextAlign::End)
                    .no_wrap()
                    .width(Length::px(DEGREES))
            });
            bar.height(Length::px(BAR)).grow(1.0);
            rolled(forecast_view.degrees(day.high), |high| {
                high.label()
                    .medium()
                    .align(TextAlign::End)
                    .no_wrap()
                    .width(Length::px(DEGREES))
            });
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .grow(1.0)
        .fill_width()
        .build()
    }))
    .fill_width()
    .build()
}
