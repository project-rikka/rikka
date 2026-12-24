use rikka_app::prelude::*;

use crate::command::Command;
use crate::modeler::Modeler;
use crate::tool::Tool;

const RAIL: f32 = 52.0;
const TILE: f32 = 40.0;
const GLYPH: f32 = 22.0;
const PADDING: f32 = (RAIL - TILE) / 2.0;

/// The tools of the edited mesh.
pub(crate) fn rail(modeler: &Modeler) -> impl View {
    let current = modeler.tool;
    let tools = modeler.workspace.tools();
    let chosen = tools.iter().position(|tool| *tool == current);
    container(
        lazy_column(tools.len(), move |at| {
            tile(tools[at.index], tools[at.index] == current)
        })
        .selected(chosen)
        .lit(true)
        .focusable(false)
        .named(|at| at as u64)
        .gap(Space::TIGHT)
        .padding(Inset::xy(PADDING, Space::SNUG))
        .fill(),
    )
    .background(palette().surface)
    .width(RAIL)
    .fill_height()
}

fn tile(tool: Tool, is_chosen: bool) -> Element {
    let ink = match is_chosen {
        true => palette().accent,
        false => palette().text,
    };
    let chord = match (tool, tool.kind()) {
        (Tool::LoopCut, _) => Command::CutLoop,
        (_, Some(kind)) => Command::Begin(kind),
        (_, None) => Command::Pick(tool),
    };
    container(icon(tool.symbol()).extent(Length::px(GLYPH)).color(ink))
        .center()
        .on_press(move |modeler: &mut Modeler| modeler.tool = tool)
        .focusless()
        .size(TILE, TILE)
        .tooltip(chord.tooltip(tool.name()).side(TooltipSide::After))
        .any()
}
