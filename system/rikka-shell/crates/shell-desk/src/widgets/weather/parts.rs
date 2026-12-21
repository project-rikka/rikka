use rikka_format::percent;
use rikka_ui::{
    Align, Counting, Element, Label, Length, MaterialSymbol, Space, Styled, Text, TextAlign,
    TextStyled, View, motion, palette, text, tr,
};
use rikka_weather::{ATTRIBUTION, Day, Now, Report, Temperature, TemperatureUnit};
use rikka_widgets::{icon, row, row_of};
use shell_feeds::{degrees, describe, sky, symbol};

use crate::widgets::kit::{Eyebrow, counted, eyebrow, figures, rolled};

pub(super) const SMALL_TEXT: f32 = 10.0;

const CREDIT: f32 = 9.0;
const DETAIL: f32 = 12.0;
const DETAIL_GAP: f32 = 3.0;
const WET: f32 = 0.2;

pub(crate) struct WeatherView<'a> {
    pub(crate) report: &'a Report,
    pub(crate) place: &'a str,
    pub(crate) unit: TemperatureUnit,
}

impl WeatherView<'_> {
    pub(crate) fn now(&self) -> &Now {
        &self.report.now
    }

    pub(crate) fn today(&self) -> Option<&Day> {
        self.report.today()
    }

    pub(crate) fn degrees(&self, temperature: Temperature) -> String {
        degrees(temperature, self.unit)
    }

    pub(crate) fn place(&self) -> Eyebrow {
        eyebrow(Label::from(self.place)).centered()
    }

    pub(crate) fn hero(&self, size: f32, sky_size: f32) -> Element {
        let now = self.now();
        row! {
            sky(symbol(now.condition, now.daytime), sky_size);
            counted(
                &self.degrees(now.temperature),
                now.temperature.in_unit(self.unit),
                size,
            );
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .build()
    }

    pub(crate) fn summary(&self, style: impl FnOnce(Text) -> Text) -> Element {
        let now = self.now();
        let condition = describe(now.condition);
        let summary = match now.feels_like {
            Some(feels) => tr!(
                "shell.desk.widget.weather.feels",
                condition = condition.as_str(),
                feels = self.degrees(feels).as_str(),
            ),
            None => condition,
        };
        rolled(summary, |summary| {
            style(summary)
                .muted()
                .align(TextAlign::Center)
                .no_wrap()
                .fill_width()
        })
    }

    pub(crate) fn condition(&self) -> Element {
        rolled(describe(self.now().condition), |condition| {
            condition
                .label()
                .medium()
                .align(TextAlign::Center)
                .no_wrap()
                .fill_width()
        })
    }

    pub(crate) fn range(&self) -> Option<Element> {
        let today = self.today()?;
        Some(rolled(
            tr!(
                "shell.desk.widget.weather.high-low",
                high = self.degrees(today.high).as_str(),
                low = self.degrees(today.low).as_str(),
            ),
            |range| {
                range
                    .caption()
                    .muted()
                    .align(TextAlign::Center)
                    .no_wrap()
                    .fill_width()
            },
        ))
    }

    pub(crate) fn details(&self, air: Option<Element>) -> Element {
        let now = self.now();
        let chips = [
            now.humidity.map(|humidity| {
                (
                    Some(MaterialSymbol::WATER_DROP),
                    percent(humidity),
                    humidity,
                )
            }),
            now.uv_index.map(|uv| (None, format!("UV {uv:.0}"), uv)),
        ]
        .into_iter()
        .enumerate()
        .filter_map(|(kind, chip)| chip.map(|chip| (kind, chip)))
        .map(|(kind, (symbol, shown_text, value))| {
            motion::swap(
                kind,
                row! {
                    if let Some(symbol) = symbol {
                        icon(symbol)
                            .extent(Length::px(DETAIL))
                            .color(palette().text_muted);
                    }
                    text(shown_text)
                        .caption()
                        .muted()
                        .no_wrap()
                        .odometer(Counting::Value(f64::from(value)));
                }
                .gap(DETAIL_GAP)
                .align_items(Align::Center),
            )
        })
        .chain(air);
        row_of(chips)
            .gap(Space::NORMAL)
            .align_items(Align::Center)
            .build()
    }

    pub(crate) fn credit(&self) -> Element {
        rolled(ATTRIBUTION.to_owned(), |credit| {
            credit
                .text_size(CREDIT)
                .faint()
                .align(TextAlign::Center)
                .no_wrap()
                .fill_width()
        })
    }
}

#[must_use]
pub(super) fn wet(chance: Option<f32>) -> Option<String> {
    chance.filter(|chance| *chance >= WET).map(percent)
}

#[must_use]
pub(super) fn chance(chance: Option<f32>) -> Text {
    figures(Label::from(wet(chance).unwrap_or_default()))
        .text_size(SMALL_TEXT)
        .color(palette().accent)
        .no_wrap()
}
