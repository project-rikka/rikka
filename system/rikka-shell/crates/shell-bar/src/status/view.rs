use rikka_format::percent;
use rikka_sound::Volume;
use rikka_types::{Point, PointerButton, Rect};
use rikka_ui::{
    Align, Axis, Counting, Length, MaterialSymbol, Space, TextStyled, View, motion, palette, text,
};
use rikka_widgets::{container, icon};
use shell_feeds::{Daemons, symbols};
use shell_kit::{highlight_button, presses};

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
    pub(crate) volume_level: bool,
    pub(crate) axis: Axis,
}

pub(crate) fn status(status: Status<'_>) -> impl View {
    let Status {
        daemons,
        bell,
        percentage,
        volume_level,
        axis,
    } = status;
    let graph = daemons.sound().state();
    let network = daemons.network().state();
    let palette = palette();
    let battery = daemons.battery().main().map(|battery| {
        let battery_symbol = symbols::battery(&battery);
        axis::line(axis, [symbol(battery_symbol)])
            .extend(percentage.then(|| {
                text(percent(battery.charge))
                    .label()
                    .no_wrap()
                    .color(palette.text)
                    .odometer(Counting::Value(f64::from(battery.charge)))
            }))
            .gap(Space::TIGHT)
            .align_items(Align::Center)
    });
    let line = axis::line(axis, battery)
        .extend(graph.source().map(|source| {
            let sign = symbols::microphone(Some(&source.volume));
            motion::mark(MICROPHONE, symbol(sign))
        }))
        .extend(
            graph
                .sink()
                .map(|sink| motion::mark(SOUND, speaker(&sink.volume, volume_level, axis))),
        )
        .extend(network.radio().map(|_| {
            let sign = symbols::wireless(network.is_wireless_on(), network.joined());
            motion::mark(WIRELESS, symbol(sign))
        }))
        .extend(bell.map(|bell| motion::mark((BELL, bell.is_quiet()), bell)))
        .push(symbol(MaterialSymbol::POWER_SETTINGS_NEW))
        .gap(PITCH)
        .align_items(Align::Center);
    highlight_button(
        container(line).padding(axis::padding(axis, INSET, DEPTH)),
        |bar: &mut Bar, _: Rect| bar.open(),
    )
    .filled(palette.surface)
    .radius(RADIUS)
}

fn speaker(volume: &Volume, level: bool, axis: Axis) -> impl View {
    let palette = palette();
    let shown = axis::line(axis, [symbol(symbols::sound(Some(volume))).build()])
        .extend(level.then(|| {
            let level = percent(volume.level());
            motion::roll(
                level.clone(),
                text(level).label().no_wrap().color(match volume.muted() {
                    true => palette.text_muted,
                    false => palette.text,
                }),
            )
        }))
        .gap(Space::TIGHT)
        .align_items(Align::Center);
    presses(shown)
        .on_scroll(|bar: &mut Bar, detents: f32| bar.nudge_volume(detents))
        .on_press(|bar: &mut Bar, button: PointerButton, _: Point| {
            if button != PointerButton::Middle {
                return false;
            }
            bar.toggle_mute();
            true
        })
}

fn symbol(symbol: MaterialSymbol) -> impl View {
    icon(symbol)
        .extent(Length::px(SYMBOL))
        .color(palette().text)
}
