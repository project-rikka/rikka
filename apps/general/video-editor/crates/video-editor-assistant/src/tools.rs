use std::sync::Arc;

use rikka_assist::{Params, Prepared, Result};
use rikka_assist_steps::kind::{choice, flag, integer, number, text, text_or_integer, texts};
use rikka_assist_steps::{Parsed, schema as steps_schema};
use rikka_tool::{Function, Schema, Value};

use crate::order::Order;
use crate::parse;
use crate::steps::STEPS;
use crate::tool::Tool;
use crate::tool_host::ToolHost;
use crate::vocabulary::{QUALITIES, TARGETS};

type Reading = fn(Value) -> Parsed<Order>;

fn reading(tool: Tool) -> Reading {
    match tool {
        Tool::Project => parse::project,
        Tool::Media => parse::media,
        Tool::Shots => parse::shots,
        Tool::Listen => parse::listen,
        Tool::View => parse::view,
        Tool::Edit => parse::edit,
        Tool::Show => parse::show,
        Tool::History => parse::history,
        Tool::Fonts => parse::fonts,
        Tool::Save => parse::save,
        Tool::Open => parse::open,
        Tool::New => parse::new,
        Tool::Export => parse::export,
    }
}

pub fn order(tool: &str, input: Value) -> std::result::Result<Order, String> {
    let known = rikka_assist::tool_named("Video Editor", &Tool::ALL, Tool::stem, tool)?;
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
                |host, order, progress| host.handle(order, progress),
            )
        })
        .collect())
}

fn moments() -> Schema {
    Schema::array(text_or_integer())
}

fn frames() -> Vec<(&'static str, Schema)> {
    vec![
        ("at", moments()),
        ("from", text_or_integer()),
        ("to", text_or_integer()),
        ("count", integer()),
        ("cuts", flag()),
        ("width", integer()),
    ]
}

fn view_after() -> Schema {
    let shown = frames()
        .into_iter()
        .fold(Schema::object(), |shown, (name, schema)| {
            shown.optional(name, schema)
        });
    Schema::any_of([flag(), shown.closed()])
}

fn params(tool: Tool) -> Params {
    let params = Params::new();
    match tool {
        Tool::Project => params
            .optional("clip", text_or_integer())
            .optional("from", text_or_integer())
            .optional("to", text_or_integer()),
        Tool::Media => params.optional("paths", texts()),
        Tool::Shots => params
            .needed("media", text())
            .optional("sheet", flag())
            .optional("width", integer()),
        Tool::Listen => params
            .optional("source", text())
            .optional("from", text_or_integer())
            .optional("to", text_or_integer())
            .optional("silence", number())
            .optional("shortest", text_or_integer())
            .optional("beats", flag())
            .optional("curve", integer()),
        Tool::View => frames().into_iter().fold(
            params.optional("source", text()),
            |params, (name, schema)| params.optional(name, schema),
        ),
        Tool::Edit => params
            .needed("name", text())
            .needed("steps", steps_schema(STEPS))
            .optional("view", view_after()),
        Tool::Show => params
            .optional("at", text_or_integer())
            .optional("play", flag())
            .optional("select", moments()),
        Tool::History => params
            .needed("action", choice(["list", "undo", "redo"]))
            .optional("steps", integer()),
        Tool::Fonts => params.optional("search", text()),
        Tool::Save => params.optional("path", text()),
        Tool::Open => params.needed("path", text()).optional("discard", flag()),
        Tool::New => params.optional("discard", flag()),
        Tool::Export => params
            .optional(
                "target",
                choice(TARGETS.names().into_iter().chain([parse::CAPTIONS])),
            )
            .optional("quality", choice(QUALITIES.names()))
            .optional("path", text())
            .optional("range", choice(["all", "marks"]))
            .optional("from", text_or_integer())
            .optional("to", text_or_integer())
            .optional("at", text_or_integer())
            .optional("short_side", integer())
            .optional("layer", integer())
            .optional("overwrite", flag()),
    }
}
