use std::sync::Arc;

use rikka_assist::{Params, Prepared, Result};
use rikka_assist_steps::kind::{choice, flag, integer, integers, number, text};
use rikka_assist_steps::{Parsed, schema as steps_schema};
use rikka_tool::{Function, Schema, Value};

use crate::parse::{EXPORT_FORMATS, FILMS};
use crate::queries::{self, ACTIONS, ASPECTS, PROJECTIONS, ROLES, SHELVES, TARGETS};
use crate::request::ToolRequest;
use crate::steps::{STEPS, placement};
use crate::tool::Tool;
use crate::tool_error::ToolError;
use crate::tool_host::ToolHost;
use crate::{edit, look};

type Reading = fn(Value) -> Parsed<ToolRequest>;

fn reading(tool: Tool) -> Reading {
    match tool {
        Tool::Scene => queries::scene,
        Tool::Inspect => queries::inspect,
        Tool::Look => |input| look::look(input).map_err(|error| error.to_string()),
        Tool::Nodes => |input| look::nodes(input).map_err(|error| error.to_string()),
        Tool::Library => queries::library,
        Tool::Render => queries::render,
        Tool::Edit => edit::edit,
        Tool::Timeline => queries::timeline,
        Tool::History => queries::history,
        Tool::Import => queries::import,
        Tool::RemoveFigure => queries::remove_figure,
        Tool::New => queries::new,
        Tool::Open => queries::open,
        Tool::Save => queries::save,
        Tool::Export => queries::export,
    }
}

pub fn request(tool: &str, input: Value) -> std::result::Result<ToolRequest, String> {
    let known = rikka_assist::tool_named("Animator", &Tool::ALL, Tool::stem, tool)?;
    reading(known)(input)
}

pub(crate) fn declarations(prepared: &Prepared) -> Result<Vec<rikka_tool::Tool>> {
    prepared.declare(&Tool::ALL, params)
}

pub(crate) fn declare(prepared: &Prepared, tool_host: &Arc<dyn ToolHost>) -> Result<Vec<Function>> {
    Ok(declarations(prepared)?
        .into_iter()
        .zip(Tool::ALL)
        .map(|(declared, tool)| {
            rikka_assist::function(
                declared,
                move |input| reading(tool)(input).map_err(ToolError::Arguments),
                Arc::clone(tool_host),
                |tool_host, request, progress| tool_host.handle(request, progress),
            )
        })
        .collect())
}

fn film() -> Schema {
    Schema::any_of([choice(FILMS), placement()])
}

fn view_after() -> Schema {
    Schema::any_of([
        flag(),
        Schema::object()
            .optional("frames", integers())
            .optional("camera", film())
            .optional("width", integer())
            .closed(),
    ])
}

fn files() -> Schema {
    Schema::array(
        Schema::object()
            .param("path", text())
            .optional("as", choice(ROLES.map(|(name, _)| name)))
            .optional("onto", text())
            .optional("member", text())
            .optional("clip", integer())
            .closed(),
    )
}

fn params(tool: Tool) -> Params {
    let params = Params::new();
    match tool {
        Tool::Scene => params,
        Tool::Inspect => params
            .needed("subject", text())
            .optional(
                "aspects",
                Schema::array(choice(ASPECTS.map(|(name, _)| name))),
            )
            .optional("frame", integer()),
        Tool::Look => params.optional("graph", text()).optional("figure", text()),
        Tool::Nodes => params
            .needed("graph", choice(["world", "composite", "material"]))
            .optional("search", text()),
        Tool::Library => params
            .optional("shelf", choice(SHELVES.map(|(name, _)| name)))
            .optional("search", text()),
        Tool::Render => params
            .optional("frames", integers())
            .optional("camera", film())
            .optional("width", integer()),
        Tool::Edit => params
            .needed("name", text())
            .needed("steps", steps_schema(STEPS))
            .optional("view", view_after()),
        Tool::Timeline => params
            .optional("frame", integer())
            .optional("play", flag())
            .optional("subject", text()),
        Tool::History => params
            .needed("action", choice(ACTIONS))
            .optional("steps", integer()),
        Tool::Import => params.needed("files", files()),
        Tool::RemoveFigure => params.needed("figure", text()),
        Tool::New => params.optional("discard", flag()),
        Tool::Open => params.needed("path", text()).optional("discard", flag()),
        Tool::Save => params.optional("path", text()),
        Tool::Export => params
            .needed("target", choice(TARGETS))
            .needed("path", text())
            .optional("from", integer())
            .optional("to", integer())
            .optional("fps", number())
            .optional("quality", integer())
            .optional("projection", choice(PROJECTIONS))
            .optional("sound", flag())
            .optional("frame", integer())
            .optional("camera", film())
            .optional("subject", text())
            .optional("format", choice(EXPORT_FORMATS))
            .optional("meshes", flag()),
    }
}
