use std::time::Duration;

use rikka_battery::{Charge, Reading};
use rikka_power::{Action, State as PowerState};
use rikka_ui::{
    Align, Counting, Element, Inset, Label, Length, MaterialSymbol, Space, Styled, TextStyled,
    View, motion, palette, text, tr,
};
use rikka_widgets::{ControlSize, button, column, column_of, icon, row, spacer};
use shell_feeds::symbols;

use crate::centre::state::Centre;
use crate::centre::view::{Readings, power, tile};

const HELD: &str = "centre.held-awake";

pub(crate) fn view(centre: &Centre, readings: &Readings) -> Element {
    let line = row! {
        for action in power::actions(readings.power.capabilities) {
            action;
        }
        spacer().grow(1.0);
        if let Some(battery) = &readings.battery {
            readout(battery);
        }
        tile::round(MaterialSymbol::SETTINGS, Centre::settings)
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .fill_width()
    .padding(Inset::xy(tile::PADDING, 0.0));
    column! {
        line;
        readings.power.error.as_ref().map(|refused| tile::refusal(&refused.reason));
        if centre.is_held_awake() {
            motion::unfold(HELD, held_awake(&readings.power));
        }
    }
    .fill_width()
    .build()
}

fn held_awake(power: &PowerState) -> impl View {
    let holders = power.idle_holders().map(|holder| {
        text(tr!(
            "shell.centre.held-awake",
            app = holder.who.as_str(),
            reason = holder.why.as_str()
        ))
        .caption()
        .muted()
        .build()
    });
    column! {
        column_of(holders).gap(Space::TIGHT).fill_width();
        row! {
            spacer().grow(1.0);
            button(text(tr!("shell.centre.stay-awake")))
                .ghost()
                .control_size(ControlSize::Small)
                .on_press(Centre::stay_awake);
            button(text(tr!("shell.centre.sleep-anyway")))
                .danger()
                .control_size(ControlSize::Small)
                .on_press(|centre: &mut Centre| centre.ask(Action::Suspend));
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width();
    }
    .gap(Space::SNUG)
    .padding(Inset::xy(tile::PADDING, Space::SNUG.px()))
    .fill_width()
}

fn readout(battery: &Reading) -> impl View {
    let palette = palette();
    let charge = (battery.charge * 100.0).round() as u8;
    let battery_symbol = symbols::battery(battery);
    let remaining = taskbar_visibility(battery);
    row! {
        icon(battery_symbol)
            .extent(Length::px(tile::ICON))
            .color(match battery.state {
                Charge::Charging => palette.success,
                _ if battery.charge <= 0.1 => palette.danger,
                _ => palette.text,
            });
        text(format!("{charge}%"))
            .label()
            .medium()
            .odometer(Counting::Value(f64::from(charge)));
        motion::swap(
            remaining.clone(),
            text(remaining).text_size(tile::DETAIL).muted().no_wrap(),
        )
    }
    .gap(Space::TIGHT)
    .align_items(Align::Center)
}

fn taskbar_visibility(battery: &Reading) -> Label {
    match (battery.state, battery.left) {
        (Charge::Full, _) => tr!("shell.centre.charged"),
        (Charge::Charging, None) => tr!("shell.centre.charging"),
        (Charge::Charging, Some(left)) => {
            tr!("shell.centre.until-full", time = clock(left).as_str())
        }
        (_, Some(left)) => tr!("shell.centre.left", time = clock(left).as_str()),
        (_, None) => Label::from(""),
    }
}

fn clock(left: Duration) -> String {
    let minutes = left.as_secs() / 60;
    format!("{}:{:02}", minutes / 60, minutes % 60)
}
