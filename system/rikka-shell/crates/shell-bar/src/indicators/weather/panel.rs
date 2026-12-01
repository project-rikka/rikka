use std::time::SystemTime;

use rikka_ui::{
    Align, Element, Inset, Label, Length, MaterialSymbol, Space, Styled, TextAlign, TextStyled,
    View, motion, palette, text, tr,
};
use rikka_weather::{ATTRIBUTION, Day, Hour, Report, Spot, State, TemperatureUnit};
use rikka_widgets::{ControlSize, button, column, column_of, container, icon, row, row_of};
use shell_feeds::marks::span;
use shell_feeds::{
    Feeds, NameLength, TemperatureRange, degrees, describe, percent, sky, symbol, weekday,
};

use crate::dropdown_panel::ROW_INSET;
use crate::indicators::parts::rule;

const CONTENT: &str = "weather.content";
const SKY: f32 = 40.0;
const NOW: f32 = 30.0;
const PLACE_SYMBOL: f32 = 14.0;
const REFRESH: f32 = 16.0;
const CHIP: f32 = 13.0;
const HOURS: usize = 6;
const HOUR_SKY: f32 = 20.0;
const DAYS: usize = 5;
const DAY_SKY: f32 = 18.0;
const DAY_NAME: f32 = 44.0;
const DEGREES: f32 = 34.0;
const BAR: f32 = 4.0;
const LINE: f32 = 2.0;

pub(super) fn view(feeds: &Feeds) -> Element {
    let state = feeds.services.weather().state();
    let unit = feeds.scale.get();
    column! {
        header(&state, feeds);
        motion::swap(
            (CONTENT, state.report.is_some()),
            match &state.report {
                Some(report) => body(report, unit),
                None => waiting(&state),
            },
        );
    }
    .gap(Space::HAIR)
    .align_items(Align::Stretch)
    .fill_width()
    .build()
}

fn header(state: &State, feeds: &Feeds) -> impl View {
    let place = state
        .place
        .as_ref()
        .or(state.report.as_ref().map(|report| &report.place))
        .map_or_else(
            || tr!("shell.indicators.weather.title"),
            |place| Label::from(place.name.as_str()),
        );
    let services = feeds.services.clone();
    row! {
        (state.spot == Spot::Here).then(|| {
            icon(MaterialSymbol::NEAR_ME)
                .extent(Length::px(PLACE_SYMBOL))
                .color(palette().text_muted)
        });
        container(motion::swap(place.clone(), text(place).label().medium().no_wrap())).grow(1.0);
        button(icon(MaterialSymbol::REFRESH).extent(Length::px(REFRESH)))
            .icon_only()
            .ghost()
            .control_size(ControlSize::Small)
            .enabled(!state.refreshing)
            .on_press(move || services.weather().refresh());
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .fill_width()
    .padding(Inset::edges(Space::TIGHT, Space::TIGHT, 0.0, ROW_INSET))
}

fn waiting(state: &State) -> Element {
    let message = match state.error {
        Some(_) => tr!("shell.indicators.weather.unavailable"),
        None => tr!("shell.indicators.weather.loading"),
    };
    container(motion::swap(
        message.clone(),
        text(message).caption().muted(),
    ))
    .padding(Inset::xy(ROW_INSET, Space::SNUG))
    .build()
}

fn body(report: &Report, unit: TemperatureUnit) -> Element {
    column! {
        now(report, unit);
        chips(report);
        hours(report, unit);
        rule();
        days(report, unit);
        container(
            text(ATTRIBUTION)
                .caption()
                .faint()
                .align(TextAlign::End)
                .no_wrap()
                .fill_width(),
        )
        .fill_width()
        .padding(Inset::edges(Space::HAIR, ROW_INSET, Space::TIGHT, ROW_INSET));
    }
    .gap(Space::TIGHT)
    .align_items(Align::Stretch)
    .fill_width()
    .build()
}

fn now(report: &Report, unit: TemperatureUnit) -> impl View {
    let now = &report.now;
    let temperature = degrees(now.temperature, unit);
    let condition = describe(now.condition);
    let today = report.today();
    row! {
        sky(symbol(now.condition, now.daytime), SKY);
        column! {
            motion::roll(
                temperature.clone(),
                text(temperature).text_size(NOW).light().no_wrap(),
            );
            motion::swap(condition.clone(), text(condition).caption().muted().no_wrap());
        }
        .gap(LINE)
        .grow(1.0);
        column! {
            today.map(|today| {
                let range = tr!(
                    "shell.island.high-low",
                    high = degrees(today.high, unit).as_str(),
                    low = degrees(today.low, unit).as_str(),
                );
                motion::roll(range.to_string(), text(range).caption().no_wrap())
            });
            now.feels_like.map(|feels| {
                let feels = tr!(
                    "shell.indicators.weather.feels-like",
                    temperature = degrees(feels, unit).as_str(),
                );
                motion::roll(feels.to_string(), text(feels).caption().muted().no_wrap())
            });
        }
        .gap(LINE)
        .align_items(Align::End);
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .fill_width()
    .padding(Inset::xy(ROW_INSET, 0.0))
}

fn chips(report: &Report) -> impl View {
    let now = &report.now;
    let chips = [
        now.humidity
            .map(|humidity| (MaterialSymbol::WATER_DROP, percent(humidity))),
        now.uv_index
            .map(|uv| (MaterialSymbol::CLEAR_DAY, format!("UV {uv:.0}"))),
        report
            .hours_from(SystemTime::now())
            .first()
            .and_then(|hour| hour.precipitation_chance)
            .map(|chance| (MaterialSymbol::UMBRELLA, percent(chance))),
    ];
    row_of(chips.into_iter().flatten().map(|(symbol, shown)| {
        motion::roll(
            shown.clone(),
            row! {
                icon(symbol)
                    .extent(Length::px(CHIP))
                    .color(palette().text_muted);
                text(shown).caption().muted().no_wrap();
            }
            .gap(LINE)
            .align_items(Align::Center),
        )
    }))
    .gap(Space::NORMAL)
    .align_items(Align::Center)
    .padding(Inset::xy(ROW_INSET, 0.0))
}

fn hours(report: &Report, unit: TemperatureUnit) -> impl View {
    let coming: Vec<&Hour> = report
        .hours_from(SystemTime::now())
        .iter()
        .take(HOURS)
        .collect();
    row_of(coming.into_iter().enumerate().map(|(index, hour)| {
        let when = match index {
            0 => tr!("shell.indicators.weather.now"),
            _ => tr!(
                "shell.indicators.weather.hour",
                hour = report.local(hour.at).hour(),
            ),
        };
        let shown = degrees(hour.temperature, unit);
        column! {
            motion::roll(
                when.to_string(),
                text(when).caption().muted().align(TextAlign::Center).no_wrap().fill_width(),
            );
            sky(symbol(hour.condition, hour.daytime), HOUR_SKY);
            motion::roll(
                shown.clone(),
                text(shown).caption().medium().align(TextAlign::Center).no_wrap().fill_width(),
            );
        }
        .gap(LINE)
        .align_items(Align::Center)
        .grow(1.0)
        .min_width(0.0)
        .build()
    }))
    .fill_width()
    .padding(Inset::xy(ROW_INSET, Space::HAIR))
}

fn days(report: &Report, unit: TemperatureUnit) -> impl View {
    let days: Vec<&Day> = report
        .days_from(SystemTime::now())
        .iter()
        .take(DAYS)
        .collect();
    let current = report.now.temperature;
    let range = TemperatureRange::spanning(days.iter().copied(), current);
    column_of(days.into_iter().enumerate().map(|(index, day)| {
        let name = match index {
            0 => tr!("shell.indicators.weather.today"),
            _ => weekday(day.date.weekday(), NameLength::Short),
        };
        let bar = span(
            range.fraction(day.low),
            range.fraction(day.high),
            palette().accent,
        );
        let bar = match index {
            0 => bar.marked(range.fraction(current)),
            _ => bar,
        };
        let (low, high) = (degrees(day.low, unit), degrees(day.high, unit));
        row! {
            text(name).caption().no_wrap().width(Length::px(DAY_NAME));
            sky(symbol(day.condition, true), DAY_SKY);
            motion::roll(
                low.clone(),
                text(low)
                    .caption()
                    .muted()
                    .align(TextAlign::End)
                    .no_wrap()
                    .width(Length::px(DEGREES)),
            );
            bar.height(Length::px(BAR)).grow(1.0);
            motion::roll(
                high.clone(),
                text(high)
                    .caption()
                    .medium()
                    .no_wrap()
                    .width(Length::px(DEGREES)),
            );
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width()
        .padding(Inset::xy(ROW_INSET, Space::HAIR))
        .build()
    }))
    .fill_width()
}
