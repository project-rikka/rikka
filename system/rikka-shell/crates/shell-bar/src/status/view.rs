use rikka_types::Color;
use rikka_ui::{
    Align, Axis, Length, MaterialSymbol, Space, TextStyled, View, motion, palette, text, theme,
};
use rikka_widgets::{container, icon};
use shell_feeds::{Daemons, percent, symbols};

use crate::axis;
use crate::cluster::{DEPTH, INSET, PITCH, RADIUS, SYMBOL};
use crate::state::Bar;
use crate::status::bell::Bell;

const MICROPHONE: &str = "status.microphone";
const SOUND: &str = "status.sound";
const WIRELESS: &str = "status.wireless";
const BELL: &str = "status.bell";

pub(crate) struct Status<'a> {
    pub(crate) daemons: &'a Daemons,
    pub(crate) bell: Option<Bell>,
    pub(crate) percentage: bool,
    pub(crate) hovered: bool,
    pub(crate) axis: Axis,
}

pub(crate) fn status(status: Status<'_>) -> impl View {
    let Status {
        daemons,
        bell,
        percentage,
        hovered,
        axis,
    } = status;
    let graph = daemons.sound().state();
    let network = daemons.network().state();
    let palette = palette();
    let battery = daemons.battery().main().map(|battery| {
        let battery_symbol = symbols::battery(&battery);
        axis::line(axis, [symbol(battery_symbol)])
            .extend(percentage.then(|| {
                let charge = percent(battery.charge);
                motion::roll(
                    charge.clone(),
                    text(charge).label().no_wrap().color(palette.text),
                )
            }))
            .gap(Space::TIGHT)
            .align_items(Align::Center)
    });
    container(
        axis::line(axis, battery)
            .extend(graph.source().map(|source| {
                let sign = symbols::microphone(Some(&source.volume));
                motion::mark(MICROPHONE, symbol(sign))
            }))
            .extend(graph.sink().map(|sink| {
                let sign = symbols::sound(Some(&sink.volume));
                motion::mark(SOUND, symbol(sign))
            }))
            .extend(network.radio().map(|_| {
                let sign = symbols::wireless(network.is_wireless_on(), network.joined());
                motion::mark(WIRELESS, symbol(sign))
            }))
            .extend(bell.map(|bell| motion::mark((BELL, bell.is_quiet()), bell)))
            .push(symbol(MaterialSymbol::POWER_SETTINGS_NEW))
            .gap(PITCH)
            .align_items(Align::Center),
    )
    .background(match hovered {
        true => theme().hovered(palette.background),
        false => Color::TRANSPARENT,
    })
    .radius(RADIUS)
    .padding(axis::padding(axis, INSET, DEPTH))
    .on_hover(|bar: &mut Bar, over: bool| bar.hover(over))
    .on_press(Bar::open)
}

fn symbol(symbol: MaterialSymbol) -> impl View {
    icon(symbol)
        .extent(Length::px(SYMBOL))
        .color(palette().text)
}
