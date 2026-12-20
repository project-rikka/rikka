use std::mem::discriminant;

use rikka_format::format_duration;
use rikka_session::agents::{Agent, Doing};
use rikka_ui::{
    Align, Element, Label, Length, MaterialSymbol, Space, Styled, TextStyled, View, motion,
    palette, text, tr,
};
use rikka_widgets::{ControlSize, button, column_of, icon, row, spacer};
use shell_feeds::percent;

use crate::island::compact::tinted;
use crate::island::live::Live;
use crate::island::notice::{Tone, sensor_name, sensor_symbol, sensor_tone, who};
use crate::island::state::Island;
use crate::state::Bar;

const SYMBOL: f32 = 20.0;
const AGENTS: usize = 3;

pub(crate) fn row(live: &Live, island: &Island) -> Element {
    let sensor = match live {
        Live::Sensor { sensor, .. } => Some(*sensor),
        _ => None,
    };
    motion::unfold((discriminant(live), sensor), describe(live, island))
}

fn describe(live: &Live, island: &Island) -> Element {
    match live {
        Live::Media(_) => Element::empty(),
        Live::Recording(_) => line(
            MaterialSymbol::FIBER_MANUAL_RECORD,
            Tone::Danger,
            tr!("shell.island.recording"),
            Label::from(format_duration(island.elapsed())),
            Some(
                button(text(tr!("shell.island.stop")))
                    .danger()
                    .control_size(ControlSize::Small)
                    .on_press(|bar: &mut Bar| bar.stop_recording())
                    .build(),
            ),
        ),
        Live::Sensor { sensor, users } => line(
            sensor_symbol(*sensor),
            sensor_tone(*sensor),
            sensor_name(*sensor),
            who(users),
            None,
        ),
        Live::LowBattery { charge } => line(
            MaterialSymbol::BATTERY_ALERT,
            Tone::Danger,
            tr!("shell.island.battery-low"),
            Label::from(percent(*charge)),
            None,
        ),
        Live::Charging { charge, left } => {
            let detail = match left {
                Some(left) => tr!(
                    "shell.island.until-full",
                    charge = percent(*charge).as_str(),
                    time = format_duration(*left).as_str()
                ),
                None => Label::from(percent(*charge)),
            };
            line(
                MaterialSymbol::BOLT,
                Tone::Good,
                tr!("shell.island.charging"),
                detail,
                None,
            )
        }
        Live::Agents(board) => column_of(board.agents.iter().take(AGENTS).map(agent))
            .gap(Space::SNUG)
            .fill_width()
            .build(),
    }
}

fn agent(agent: &Agent) -> Element {
    let project = agent.project.as_str();
    let (symbol, tone, detail) = match agent.doing {
        Doing::Asking => (
            MaterialSymbol::HELP,
            Tone::Warning,
            tr!("shell.island.agent-waiting", project = project),
        ),
        Doing::Working => (
            MaterialSymbol::AUTO_AWESOME,
            Tone::Plain,
            tr!("shell.island.agent-working", project = project),
        ),
    };
    let title = match agent.title.is_empty() {
        true => tr!("shell.island.agent-untitled"),
        false => Label::from(agent.title.as_str()),
    };
    let opening = agent.id.clone();
    let open = button(text(tr!("shell.island.open")))
        .control_size(ControlSize::Small)
        .on_press(move |island: &mut Island| island.open_agent(opening.clone()))
        .build();
    motion::unfold(
        ("island.agent", agent.id.clone()),
        motion::swap(
            agent.doing == Doing::Asking,
            line(symbol, tone, title, detail, Some(open)),
        ),
    )
}

fn line(
    symbol: MaterialSymbol,
    tone: Tone,
    title: Label,
    detail: Label,
    action: Option<Element>,
) -> Element {
    row! {
        icon(symbol)
            .extent(Length::px(SYMBOL))
            .filled()
            .color(tinted(tone, palette()));
        text(title).label().medium().no_wrap();
        text(detail).label().muted().no_wrap().shrink(1.0);
        spacer().grow(1.0);
        action;
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .fill_width()
    .build()
}
