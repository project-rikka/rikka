use std::sync::Arc;

use rikka_assist::{Params, Prepared, Result};
use rikka_assist_steps::kind::{
    choice, flag, integer, number, points, rect, text, text_or_integer,
};
use rikka_assist_steps::{Parsed, schema as steps_schema};
use rikka_tool::{Function, Schema, Value};

use crate::order::Order;
use crate::parse;
use crate::steps::STEPS;
use crate::tool::Tool;
use crate::tool_host::ToolHost;
use crate::vocabulary::HISTORY;

type Reading = fn(Value) -> Parsed<Order>;

fn reading(tool: Tool) -> Reading {
    match tool {
        Tool::Document => parse::document,
        Tool::View => parse::view,
        Tool::Measure => parse::measure,
        Tool::Edit => parse::edit,
        Tool::History => parse::history,
        Tool::Fonts => parse::fonts,
        Tool::Open => parse::open,
        Tool::New => parse::new,
        Tool::Save => |input| parse::save(input, rikka_dirs::home()),
        Tool::Close => parse::close,
    }
}

pub fn order(tool: &str, input: Value) -> std::result::Result<Order, String> {
    let known = rikka_assist::tool_named("Paint", &Tool::ALL, Tool::stem, tool)?;
    reading(known)(input)
}

pub(crate) fn declarations(prepared: &Prepared) -> Result<Vec<rikka_tool::Tool>> {
    prepared.declare(&Tool::ALL, params)
}

pub(crate) fn declare(prepared: &Prepared, host: &Arc<dyn ToolHost>) -> Result<Vec<Function>> {
    Ok(declarations(prepared)?
        .into_iter()
        .zip(Tool::ALL)
        .map(|(declared, tool)| {
            rikka_assist::function(
                declared,
                reading(tool),
                Arc::clone(host),
                |host, order, _| host.handle(order),
            )
        })
        .collect())
}

fn view() -> Vec<(&'static str, Schema)> {
    vec![
        ("region", rect()),
        ("width", integer()),
        ("layer", text_or_integer()),
        ("grid", Schema::any_of([flag(), integer()])),
        ("selection", flag()),
        ("compare", flag()),
    ]
}

fn view_after() -> Schema {
    let shown = view()
        .into_iter()
        .fold(Schema::object(), |shown, (name, schema)| {
            shown.optional(name, schema)
        });
    Schema::any_of([flag(), shown.closed()])
}

fn params(tool: Tool) -> Params {
    let on_document = || Params::new().optional("document", text());
    match tool {
        Tool::Document => on_document(),
        Tool::View => view()
            .into_iter()
            .fold(on_document(), |params, (name, schema)| {
                params.optional(name, schema)
            }),
        Tool::Measure => on_document()
            .optional(
                "area",
                Schema::any_of([choice(["selection", "whole"]), rect()]),
            )
            .optional("layer", text_or_integer())
            .optional("points", points())
            .optional("radius", integer()),
        Tool::Edit => Params::new()
            .needed("name", text())
            .needed("steps", steps_schema(STEPS))
            .optional("view", view_after())
            .optional("document", text()),
        Tool::History => on_document()
            .needed("action", choice(HISTORY))
            .optional("steps", integer())
            .optional("index", integer()),
        Tool::Fonts => Params::new().optional("search", text()),
        Tool::Open => Params::new().needed("path", text()),
        Tool::New => Params::new()
            .needed("width", integer())
            .needed("height", integer())
            .optional("resolution", number())
            .optional("background", text()),
        Tool::Save => on_document()
            .optional("path", text())
            .optional("quality", integer()),
        Tool::Close => on_document().optional("discard", flag()),
    }
}
