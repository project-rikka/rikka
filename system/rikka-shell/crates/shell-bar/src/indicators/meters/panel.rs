use rikka_format::format_bytes;
use rikka_sysmon::Vitals;
use rikka_types::Color;
use rikka_ui::{
    Align, Element, Family, Inset, Label, Length, MaterialSymbol, Motion, Space, Styled,
    TextStyled, View, motion, palette, text, tr,
};
use rikka_widgets::{column, column_of, container, icon, row};
use shell_feeds::marks::{columns, span};
use shell_feeds::percent;
use shell_feeds::vitals::{
    History, RECEIVE, SEND, Trace, brief_rate, celsius, rate, uptime, used_of,
};

use crate::dropdown_panel::ROW_INSET;
use crate::indicators::Shelf;
use crate::indicators::meters::reading::{self, Reading, Tone};
use crate::indicators::meters::{Meter, Readout};
use crate::indicators::parts::{entry, fact, graph, heading, rule};

const TASK_MANAGER: &str = "rikka-task-manager";
const CONTENT: &str = "meter.content";
const TITLE_SYMBOL: f32 = 18.0;
const CORES: f32 = 26.0;
const BAR: f32 = 4.0;

pub(super) fn view(readout: &Readout, shelf: &Shelf) -> Element {
    let meter = readout.meter;
    readout.monitor.read(|history| {
        let measured = history
            .vitals()
            .and_then(|vitals| reading::read(meter, vitals).map(|reading| (vitals, reading)));
        column! {
            title(meter, measured.as_ref().map(|(_, reading)| reading));
            motion::swap(
                (CONTENT, measured.is_some()),
                match &measured {
                    Some((vitals, reading)) => body(meter, vitals, history, reading),
                    None => measuring(),
                },
            );
            rule();
            entry(tr!("shell.indicators.vitals.task-manager"), {
                let shelf = shelf.clone();
                move || shelf.launch([TASK_MANAGER])
            })
            .trailing(MaterialSymbol::OPEN_IN_NEW);
        }
        .gap(Space::HAIR)
        .align_items(Align::Stretch)
        .fill_width()
        .build()
    })
}

fn title(meter: Meter, reading: Option<&Reading>) -> impl View {
    let tone = reading.map_or(Tone::Calm, Reading::tone);
    let value = match reading {
        Some(Reading::Level { value, .. }) => Some(value.clone()),
        Some(Reading::Rates { .. }) | None => None,
    };
    row! {
        icon(meter.symbol())
            .extent(Length::px(TITLE_SYMBOL))
            .color(tone.color())
            .animate(Motion::Standard);
        text(meter.title()).label().medium().no_wrap().grow(1.0);
        value.map(|value| text(value).label().semibold().family(Family::Monospace).no_wrap());
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .fill_width()
    .padding(Inset::edges(
        Space::TIGHT,
        ROW_INSET,
        Space::HAIR,
        ROW_INSET,
    ))
}

fn measuring() -> Element {
    container(
        text(tr!("shell.indicators.vitals.measuring"))
            .caption()
            .muted(),
    )
    .padding(Inset::xy(ROW_INSET, Space::SNUG))
    .build()
}

fn body(meter: Meter, vitals: &Vitals, history: &History, reading: &Reading) -> Element {
    let color = reading.tone().color();
    let rows = match meter {
        Meter::Cpu => cpu(vitals, history, color),
        Meter::Memory => memory(vitals, history, color),
        Meter::Gpu => gpu(vitals, history, color),
        Meter::Temperature => temperature(vitals, history, color),
        Meter::Disk => disk(vitals, history),
        Meter::Network => network(vitals, history),
    };
    column_of(rows)
        .gap(Space::HAIR)
        .align_items(Align::Stretch)
        .fill_width()
        .build()
}

fn cpu(vitals: &Vitals, history: &History, color: Color) -> Vec<Element> {
    let cpu = &vitals.cpu;
    let mut rows = vec![graph(history.trace(Trace::Cpu), color).build()];
    if cpu.cores.len() > 1 {
        rows.push(
            container(
                columns(cpu.cores.iter().copied(), color)
                    .height(Length::px(CORES))
                    .fill_width(),
            )
            .fill_width()
            .padding(Inset::xy(ROW_INSET, Space::HAIR))
            .build(),
        );
    }
    if cpu.ghz > 0.0 {
        rows.push(
            fact(
                tr!("shell.indicators.vitals.frequency"),
                format!("{:.1} GHz", cpu.ghz),
            )
            .build(),
        );
    }
    if let Some(degrees) = vitals.cpu_temperature() {
        rows.push(fact(tr!("shell.indicators.vitals.temperature"), celsius(degrees)).build());
    }
    let load = &vitals.load;
    rows.extend([
        fact(
            tr!("shell.indicators.vitals.load"),
            format!("{:.2} · {:.2} · {:.2}", load.one, load.five, load.fifteen),
        )
        .build(),
        fact(
            tr!("shell.indicators.vitals.processes"),
            cpu.processes.to_string(),
        )
        .build(),
        fact(
            tr!("shell.indicators.vitals.threads"),
            cpu.threads.to_string(),
        )
        .build(),
        fact(tr!("shell.indicators.vitals.uptime"), uptime(cpu.uptime)).build(),
    ]);
    rows
}

fn memory(vitals: &Vitals, history: &History, color: Color) -> Vec<Element> {
    let memory = &vitals.memory;
    let mut rows = vec![
        graph(history.trace(Trace::Memory), color).build(),
        fact(
            tr!("shell.indicators.vitals.used"),
            used_of(memory.used, memory.total),
        )
        .build(),
        fact(
            tr!("shell.indicators.vitals.available"),
            format_bytes(memory.available),
        )
        .build(),
        fact(
            tr!("shell.indicators.vitals.cached"),
            format_bytes(memory.cached),
        )
        .build(),
    ];
    if memory.swap_total > 0 {
        rows.push(
            fact(
                tr!("shell.indicators.vitals.swap"),
                used_of(memory.swap_used, memory.swap_total),
            )
            .build(),
        );
    }
    rows
}

fn gpu(vitals: &Vitals, history: &History, color: Color) -> Vec<Element> {
    let Some(gpu) = vitals.main_gpu() else {
        return Vec::new();
    };
    let mut rows = vec![
        container(text(gpu.name.as_str()).caption().muted().no_wrap())
            .padding(Inset::xy(ROW_INSET, 0.0))
            .build(),
        graph(history.trace(Trace::Gpu), color).build(),
    ];
    if let Some(memory) = gpu.dedicated {
        rows.push(
            fact(
                tr!("shell.indicators.vitals.video-memory"),
                used_of(memory.used, memory.total),
            )
            .build(),
        );
    }
    if let Some(degrees) = gpu.temperature {
        rows.push(fact(tr!("shell.indicators.vitals.temperature"), celsius(degrees)).build());
    }
    if let Some(watts) = gpu.power {
        rows.push(
            fact(
                tr!("shell.indicators.vitals.power"),
                format!("{watts:.0} W"),
            )
            .build(),
        );
    }
    if let Some(encode) = gpu.encode {
        rows.push(fact(tr!("shell.indicators.vitals.encoder"), percent(encode)).build());
    }
    if let Some(decode) = gpu.decode {
        rows.push(fact(tr!("shell.indicators.vitals.decoder"), percent(decode)).build());
    }
    rows
}

fn temperature(vitals: &Vitals, history: &History, color: Color) -> Vec<Element> {
    let mut rows = vec![graph(history.trace(Trace::Temperature), color).build()];
    if let Some(degrees) = vitals.cpu_temperature() {
        rows.push(fact(tr!("shell.indicators.vitals.cpu"), celsius(degrees)).build());
    }
    if let Some(degrees) = vitals.main_gpu().and_then(|gpu| gpu.temperature) {
        rows.push(fact(tr!("shell.indicators.vitals.gpu"), celsius(degrees)).build());
    }
    let mut devices: Vec<(&str, f32)> = Vec::new();
    for thermal in &vitals.sensors.thermals {
        match devices.last_mut() {
            Some((chip, hottest)) if *chip == thermal.chip => {
                *hottest = hottest.max(thermal.celsius);
            }
            _ => devices.push((thermal.chip.as_str(), thermal.celsius)),
        }
    }
    if !devices.is_empty() {
        rows.push(heading(tr!("shell.indicators.vitals.sensors")).build());
    }
    rows.extend(
        devices
            .into_iter()
            .enumerate()
            .map(|(index, (chip, hottest))| {
                motion::unfold((chip, index), fact(chip, celsius(hottest)))
            }),
    );
    rows
}

fn disk(vitals: &Vitals, history: &History) -> Vec<Element> {
    let io = vitals.io();
    let mut rows = vec![
        fact(tr!("shell.indicators.vitals.read"), rate(io.read)).build(),
        fact(tr!("shell.indicators.vitals.write"), rate(io.write)).build(),
        graph(history.trace(Trace::Io), palette().accent).build(),
    ];
    if !vitals.volumes.is_empty() {
        rows.push(heading(tr!("shell.indicators.vitals.volumes")).build());
    }
    rows.extend(vitals.volumes.iter().map(|volume| {
        let mount = volume.mount.display().to_string();
        let fraction = volume.fraction();
        motion::unfold(
            mount.clone(),
            column! {
                row! {
                    text(mount).caption().no_wrap().grow(1.0).shrink(1.0);
                    text(used_of(volume.used(), volume.total))
                        .caption()
                        .muted()
                        .family(Family::Monospace)
                        .no_wrap();
                }
                .gap(Space::SNUG)
                .align_items(Align::Center)
                .fill_width();
                span(0.0, fraction, reading::fullness(fraction).color())
                    .height(Length::px(BAR))
                    .fill_width();
            }
            .gap(Space::HAIR)
            .fill_width()
            .padding(Inset::xy(ROW_INSET, Space::HAIR)),
        )
    }));
    rows
}

fn network(vitals: &Vitals, history: &History) -> Vec<Element> {
    let traffic = vitals.traffic();
    let accent = palette().accent;
    let mut rows = vec![
        fact(
            Label::from(format!(
                "{RECEIVE} {}",
                tr!("shell.indicators.vitals.download")
            )),
            rate(traffic.receive),
        )
        .build(),
        graph(history.trace(Trace::Receive), accent).build(),
        fact(
            Label::from(format!("{SEND} {}", tr!("shell.indicators.vitals.upload"))),
            rate(traffic.send),
        )
        .build(),
        graph(history.trace(Trace::Send), accent).build(),
    ];
    let links: Vec<_> = vitals.online_links().collect();
    if !links.is_empty() {
        rows.push(heading(tr!("shell.indicators.vitals.interfaces")).build());
    }
    rows.extend(links.into_iter().map(|link| {
        motion::unfold(
            link.name.clone(),
            fact(
                link.name.as_str(),
                format!(
                    "{RECEIVE} {}  {SEND} {}",
                    brief_rate(link.receive),
                    brief_rate(link.send)
                ),
            ),
        )
    }));
    rows
}
