mod charges;
mod labels;

pub(crate) use charges::Charging;
use desk_layout::{Power, Size};
use rikka_battery::{Charge, Reading};
use rikka_format::percent;
use rikka_types::Color;
use rikka_ui::{
    Align, Element, Justify, Label, Length, MaterialSymbol, Space, Styled, TextAlign, TextStyled,
    View, motion, palette, tr,
};
use rikka_widgets::{column, icon, row, spacer};
use shell_feeds::marks::span;
use shell_feeds::symbols;

use crate::widgets::card::padded;
use crate::widgets::kit::{BAR, CONTENT, LINE, counted, gauge, paired, rolled, section};
use crate::widgets::power::charges::{Charges, PowerDevice};
use crate::widgets::power::labels::{condition, named};
use crate::widgets::quiet::quiet;
use crate::widgets::sources::Sources;

const SMALL_PERCENT: f32 = 40.0;
const SMALL_SYMBOL: f32 = 28.0;
const MEDIUM_PERCENT: f32 = 52.0;
const MEDIUM_SYMBOL: f32 = 36.0;
const SHOWN: usize = 4;
const LOW: f32 = 0.2;

struct Cell {
    symbol: MaterialSymbol,
    name: Label,
    charge: f32,
    charging: bool,
}

impl Cell {
    fn tint(&self) -> Color {
        let palette = palette();
        match (self.charging, self.charge <= LOW) {
            (true, _) => palette.success,
            (false, true) => palette.danger,
            (false, false) => palette.accent,
        }
    }

    fn symbol(&self) -> MaterialSymbol {
        match self.charging {
            true => MaterialSymbol::BOLT,
            false => self.symbol,
        }
    }

    fn level(&self, symbol: f32, size: f32) -> Element {
        row! {
            icon(self.symbol())
                .extent(Length::px(symbol))
                .filled()
                .color(self.tint());
            counted(&percent(self.charge), self.charge, size);
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .build()
    }

    fn bar(&self) -> Element {
        span(0.0, self.charge, self.tint())
            .height(Length::px(BAR))
            .fill_width()
            .build()
    }

    fn gauge(&self) -> Element {
        gauge(self.symbol(), percent(self.charge), self.charge)
            .counting(self.charge)
            .tint(self.tint())
            .aside(self.name.clone())
            .build()
    }
}

#[must_use]
pub(crate) fn view(power: &Power, size: Size, sources: &Sources) -> Element {
    let charges = sources.charging.charges();
    let gadgets = match power.devices {
        true => charges.gadgets.as_slice(),
        false => &[],
    };
    let mut cells: Vec<Cell> = charges.main.iter().map(machine).collect();
    cells.extend(gadgets.iter().map(gadget));
    if cells.is_empty() {
        return quiet(
            MaterialSymbol::POWER,
            tr!("shell.desk.widget.power.plugged"),
        )
        .sized(size);
    }
    motion::swap(
        CONTENT,
        match (size, charges.main) {
            (Size::Small, _) => small(&cells[0], &charges),
            (_, Some(main)) if cells.len() == 1 => alone(&cells[0], &main, &charges),
            _ => listed(&cells),
        },
    )
}

fn machine(reading: &Reading) -> Cell {
    Cell {
        symbol: symbols::battery(reading),
        name: tr!("shell.desk.widget.power.this-computer"),
        charge: reading.charge,
        charging: reading.state == Charge::Charging,
    }
}

fn gadget(gadget: &PowerDevice) -> Cell {
    Cell {
        symbol: gadget.symbol,
        name: named(&gadget.name),
        charge: gadget.charge,
        charging: gadget.charging,
    }
}

fn status_label(cell: &Cell, charges: &Charges) -> Option<Label> {
    match &charges.main {
        Some(main) => Some(condition(main, charges.on_battery)),
        None => cell
            .charging
            .then(|| tr!("shell.desk.widget.power.charging")),
    }
}

fn small(cell: &Cell, charges: &Charges) -> Element {
    padded(
        column! {
            spacer().grow(1.0);
            cell.level(SMALL_SYMBOL, SMALL_PERCENT);
            status_label(cell, charges).map(|shown_text| {
                rolled(shown_text, |status| {
                    status
                        .caption()
                        .muted()
                        .align(TextAlign::Center)
                        .no_wrap()
                        .fill_width()
                })
            });
            spacer().grow(1.0);
            cell.bar();
        }
        .gap(LINE)
        .align_items(Align::Center)
        .fill(),
    )
}

fn alone(cell: &Cell, main: &Reading, charges: &Charges) -> Element {
    let drawing = main.rate.filter(|watts| *watts > 0.0).map(|watts| {
        tr!(
            "shell.desk.widget.power.drawing",
            watts = format!("{watts:.1}").as_str()
        )
    });
    padded(
        column! {
            spacer().grow(1.0);
            row! {
                cell.level(MEDIUM_SYMBOL, MEDIUM_PERCENT);
                spacer().grow(1.0);
                column! {
                    rolled(condition(main, charges.on_battery), |condition| {
                        condition
                            .label()
                            .muted()
                            .align(TextAlign::End)
                            .no_wrap()
                    });
                    drawing.map(|drawing| {
                        rolled(drawing, |drawing| {
                            drawing.caption().muted().align(TextAlign::End).no_wrap()
                        })
                    });
                }
                .gap(LINE)
                .align_items(Align::End)
                .shrink(1.0)
                .min_width(0.0);
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .fill_width();
            spacer().grow(1.0);
            cell.bar();
        }
        .gap(Space::SNUG)
        .fill(),
    )
}

fn listed(cells: &[Cell]) -> Element {
    padded(
        column! {
            section(tr!("shell.desk.widget.power.name"));
            paired(cells.iter().take(SHOWN).map(Cell::gauge));
        }
        .gap(Space::SNUG)
        .justify(Justify::Center)
        .fill(),
    )
}
