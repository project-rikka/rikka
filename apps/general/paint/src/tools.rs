use rikka_app::prelude::*;
use std::rc::Rc;

use rikka_widgets::column;

use crate::command::Command;
use crate::paint::Paint;
use crate::swatches;
use crate::tool::Tool;

const RAIL: f32 = 52.0;
const TILE: f32 = 40.0;
const GLYPH: f32 = 22.0;
const DIVIDER: f32 = 24.0;
const PADDING: f32 = (RAIL - TILE) / 2.0;

#[derive(Clone, Copy)]
enum Slot {
    Tool(Tool),
    Divider,
}

pub(crate) fn rail(paint: &Paint) -> impl View {
    let mut slots = Vec::new();
    let mut family = None;
    for tool in Tool::ALL {
        if family.is_some_and(|family| family != tool.family()) {
            slots.push(Slot::Divider);
        }
        family = Some(tool.family());
        slots.push(Slot::Tool(tool));
    }
    let current = paint.tool();
    let selected = slots
        .iter()
        .position(|slot| matches!(slot, Slot::Tool(tool) if *tool == current));
    let slots: Rc<[Slot]> = slots.into();
    let reached = Rc::clone(&slots);
    container(
        column! {
            lazy_column(slots.len(), move |at| match slots[at.index] {
                Slot::Tool(tool) => tool_button(tool, tool == current),
                Slot::Divider => divider(),
            })
            .selected(selected)
            .lit(true)
            .focusable(false)
            .named(|at| at as u64)
            .reachable(move |at| matches!(reached[at], Slot::Tool(_)))
            .gap(Space::TIGHT)
            .padding(Inset::xy(PADDING, Space::SNUG))
            .grow(1.0)
            .fill_width();
            swatches::swatches(paint.colors());
        }
        .align_items(Align::Center)
        .padding(Inset::xy(Space::NONE, Space::SNUG))
        .fill(),
    )
    .background(palette().surface)
    .width(RAIL)
    .fill_height()
}

pub(crate) fn menu(paint: &Paint) -> Vec<MenuItem> {
    let entry = |command: Command, label: Label| command.entry(label, paint);
    let mut items = Vec::new();
    let mut family = None;
    for tool in Tool::ALL {
        if family.is_some_and(|family| family != tool.family()) {
            items.push(menu_separator());
        }
        family = Some(tool.family());
        items.push(entry(Command::Pick(tool), tool.name()).selected(paint.tool() == tool));
    }
    items.extend([
        menu_separator(),
        entry(Command::SwapColors, tr!("paint.command.swap_colors")),
        entry(Command::ResetColors, tr!("paint.command.reset_colors")),
        menu_separator(),
        entry(Command::Thinner, tr!("paint.command.thinner")),
        entry(Command::Thicker, tr!("paint.command.thicker")),
    ]);
    items
}

fn tool_button(tool: Tool, selected: bool) -> Element {
    let ink = match selected {
        true => palette().accent,
        false => palette().text,
    };
    container(icon(tool.symbol()).extent(Length::px(GLYPH)).color(ink))
        .center()
        .on_press(move |paint: &mut Paint| paint.pick(tool))
        .focusless()
        .size(TILE, TILE)
        .tooltip(
            Command::Pick(tool)
                .tooltip(tool.name())
                .side(TooltipSide::After),
        )
        .any()
}

fn divider() -> Element {
    container(
        rule()
            .width(DIVIDER)
            .margin(Inset::xy(Space::NONE, Space::TIGHT)),
    )
    .center()
    .fill_width()
    .any()
}
