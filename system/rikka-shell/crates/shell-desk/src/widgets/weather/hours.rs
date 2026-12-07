use std::time::SystemTime;

use rikka_ui::{Align, Element, Space, Styled, TextAlign, TextStyled, View, tr};
use rikka_weather::Hour;
use rikka_widgets::{column, column_of, row_of};
use shell_feeds::{sky, symbol};

use crate::widgets::kit::rolled;
use crate::widgets::weather::parts::{SMALL_TEXT, WeatherView, chance, wet};

const SKY: f32 = 20.0;

#[must_use]
pub(crate) fn hours(forecast_view: &WeatherView<'_>, shown: usize) -> Element {
    let report = forecast_view.report;
    let coming: Vec<&Hour> = report
        .hours_from(SystemTime::now())
        .iter()
        .take(shown)
        .collect();
    let heads = coming.iter().enumerate().map(|(index, hour)| {
        let when = match index {
            0 => tr!("shell.desk.widget.weather.now"),
            _ => tr!(
                "shell.desk.widget.weather.hour",
                hour = report.local(hour.at).hour(),
            ),
        };
        column! {
            rolled(when, |when| {
                when.tabular()
                    .text_size(SMALL_TEXT)
                    .semibold()
                    .muted()
                    .align(TextAlign::Center)
                    .no_wrap()
                    .fill_width()
            });
            sky(symbol(hour.condition, hour.daytime), SKY);
            rolled(forecast_view.degrees(hour.temperature), |degrees| {
                degrees
                    .label()
                    .medium()
                    .align(TextAlign::Center)
                    .no_wrap()
                    .fill_width()
            });
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center)
        .grow(1.0)
        .min_width(0.0)
        .build()
    });
    let chances = coming
        .iter()
        .any(|hour| wet(hour.precipitation_chance).is_some())
        .then(|| {
            row_of(coming.iter().map(|hour| {
                chance(hour.precipitation_chance)
                    .align(TextAlign::Center)
                    .grow(1.0)
                    .min_width(0.0)
                    .build()
            }))
            .fill_width()
            .build()
        });
    column_of(
        [Some(row_of(heads).fill_width().build()), chances]
            .into_iter()
            .flatten(),
    )
    .gap(Space::HAIR)
    .fill_width()
    .build()
}
