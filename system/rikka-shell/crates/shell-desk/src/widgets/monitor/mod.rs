mod meters;

use desk_layout::{Meter, Monitor, Size};
pub(crate) use meters::named;
use rikka_sysmon::Vitals;
use rikka_ui::{
    Align, Element, Justify, Length, MaterialSymbol, Space, Styled, Text, TextAlign, TextStyled,
    View, motion, palette, text, tr,
};
use rikka_widgets::{column, column_of, container, row, row_of, spacer, sparkline};
use shell_feeds::marks::{columns, span};
use shell_feeds::vitals::{SAMPLES, uptime};

use crate::widgets::card::padded;
use crate::widgets::kit::{CONTENT, Eyebrow, LINE, eyebrow, figures};
use crate::widgets::live::Live;
use crate::widgets::monitor::meters::{MeterReading, gauged};
use crate::widgets::quiet::quiet;
use crate::widgets::sources::Sources;

const TASK_MANAGER: &str = "rikka-task-manager";

const BAR: f32 = 3.0;
const TILE_VALUE: f32 = 18.0;
const TILE_CHART: f32 = 30.0;
const CAPACITY: f32 = 4.0;
const CORES_WIDTH: f32 = 112.0;
const CORE_PITCH: f32 = 5.0;

struct MeterSample {
    gauged: MeterReading,
    trace: Vec<f32>,
    recorded: u64,
}

impl MeterSample {
    fn level(&self) -> f32 {
        self.gauged
            .level
            .or_else(|| self.trace.last().copied())
            .unwrap_or_default()
    }

    fn graph(&self, gridded: bool) -> Element {
        if self.gauged.meter == Meter::Disk {
            return container(
                span(0.0, self.level(), palette().accent)
                    .height(Length::px(CAPACITY))
                    .fill_width(),
            )
            .align_y(Align::Center)
            .grow(1.0)
            .min_width(0.0)
            .fill_height()
            .build();
        }
        let line =
            sparkline(self.trace.iter().copied(), SAMPLES, palette().accent).rolling(self.recorded);
        match gridded {
            true => line.grid(4, 0),
            false => line,
        }
        .grow(1.0)
        .min_width(0.0)
        .fill_height()
        .build()
    }

    fn name(&self) -> Text {
        text(self.gauged.short())
            .caption()
            .semibold()
            .muted()
            .no_wrap()
    }

    fn bar(&self) -> Element {
        column! {
            row! {
                self.name();
                spacer().grow(1.0).min_width(Space::TIGHT.px());
                figures(self.gauged.brief()).caption().medium().no_wrap();
            }
            .align_items(Align::Center)
            .fill_width();
            span(0.0, self.level(), palette().accent)
                .height(Length::px(BAR))
                .fill_width();
        }
        .gap(Space::TIGHT)
        .justify(Justify::Center)
        .grow(1.0)
        .fill_width()
        .build()
    }

    fn tile(&self) -> Element {
        row! {
            column! {
                self.name();
                figures(self.gauged.headline())
                    .text_size(TILE_VALUE)
                    .medium()
                    .no_wrap();
            }
            .gap(LINE)
            .justify(Justify::Center)
            .fill_height();
            container(self.graph(false))
                .height(Length::px(TILE_CHART))
                .grow(1.0)
                .min_width(0.0);
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .grow(1.0)
        .min_width(0.0)
        .fill_height()
        .build()
    }

    fn block(&self, vitals: &Vitals) -> Element {
        let gauged = &self.gauged;
        let cores = (gauged.meter == Meter::Cpu && vitals.cpu.cores.len() > 1).then(|| {
            let width = (vitals.cpu.cores.len() as f32 * CORE_PITCH).min(CORES_WIDTH);
            columns(vitals.cpu.cores.iter().copied(), palette().accent)
                .width(Length::px(width))
                .fill_height()
        });
        column! {
            row! {
                text(gauged.label()).label().semibold().no_wrap().shrink(0.0);
                if let Some(detail) = &gauged.detail {
                    figures(detail.clone())
                        .caption()
                        .muted()
                        .no_wrap()
                        .shrink(1.0)
                        .min_width(0.0);
                }
                spacer().grow(1.0).min_width(Space::SNUG.px());
                figures(gauged.shown.clone())
                    .label()
                    .semibold()
                    .align(TextAlign::End)
                    .no_wrap()
                    .shrink(0.0);
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .fill_width();
            row! {
                self.graph(true);
                cores;
            }
            .gap(Space::SNUG)
            .grow(1.0)
            .fill_width();
        }
        .gap(Space::TIGHT)
        .grow(1.0)
        .fill_width()
        .build()
    }
}

#[must_use]
pub(crate) fn view(monitor: &Monitor, size: Size, sources: &Sources) -> Element {
    let drawn = sources.machine.with(|history| {
        let vitals = history.vitals()?;
        let meters: Vec<MeterSample> = monitor
            .meters
            .iter()
            .filter_map(|meter| gauged(*meter, vitals))
            .map(|gauged| MeterSample {
                trace: history.trace(gauged.trace()),
                recorded: history.recorded(),
                gauged,
            })
            .collect();
        Some(motion::swap(
            CONTENT,
            match size {
                Size::Small => small(&meters),
                Size::Medium => medium(&meters),
                Size::Large | Size::ExtraLarge => large(vitals, &meters),
            },
        ))
    });
    let drawn = drawn.unwrap_or_else(|| {
        quiet(
            MaterialSymbol::MONITORING,
            tr!("shell.desk.widget.monitor.measuring"),
        )
        .sized(size)
    });
    container(drawn)
        .on_press(|live: &mut Live| live.desk_scene().launch([TASK_MANAGER]))
        .fill()
        .build()
}

fn heading(vitals: &Vitals) -> Eyebrow {
    let up = uptime(vitals.cpu.uptime).to_string();
    eyebrow(tr!("shell.desk.widget.monitor.title")).trailing(tr!(
        "shell.desk.widget.monitor.summary",
        up = up.as_str(),
        load = format!("{:.2}", vitals.load.one).as_str(),
    ))
}

fn small(meters: &[MeterSample]) -> Element {
    padded(
        column_of(meters.iter().map(MeterSample::bar))
            .gap(Space::SNUG)
            .fill(),
    )
}

fn medium(meters: &[MeterSample]) -> Element {
    let rows = match meters.len() {
        0..=2 => 1,
        _ => 2,
    };
    let across = meters.len().div_ceil(rows).max(1);
    padded(
        column_of(meters.chunks(across).map(|line| {
            row_of(line.iter().map(MeterSample::tile))
                .gap(Space::ROOMY)
                .grow(1.0)
                .fill_width()
        }))
        .gap(Space::SNUG)
        .fill(),
    )
}

fn large(vitals: &Vitals, meters: &[MeterSample]) -> Element {
    padded(
        column! {
            heading(vitals);
            column_of(meters.iter().map(|metered| metered.block(vitals)))
                .gap(Space::ROOMY)
                .grow(1.0)
                .fill_width();
        }
        .gap(Space::ROOMY)
        .fill(),
    )
}
