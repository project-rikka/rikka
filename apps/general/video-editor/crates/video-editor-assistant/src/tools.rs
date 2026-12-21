use std::sync::Arc;

use rikka_assist::{Prepared, Result};
use rikka_prompt::{Facts, Prompt};
use rikka_tool::{Function, Schema, ToolBuilder, Value};

use crate::order::Order;
use crate::parse::{self, tables};
use crate::time::Parsed;
use crate::tool::Tool;
use crate::tool_host::ToolHost;
use crate::vocabulary::{
    ALIGNMENTS, ALIGNS, ANIMATIONS, DIRECTIONS, EASINGS, EDGES, FADE_SHAPES, INTERPOLATIONS, LOOPS,
    MARKER_COLORS, PLACINGS, QUALITIES, SHAPES, STREAMS, TARGETS, TRANSITIONS,
};

type Reading = fn(Value) -> Parsed<Order>;

struct ToolDescriber<'a> {
    prompt: &'a Prompt,
    facts: &'a Facts,
}

impl ToolDescriber<'_> {
    fn describe(&self, name: &str, schema: Schema) -> Result<Schema> {
        Ok(schema.describe(self.prompt.param(name, self.facts)?))
    }
}

fn choice(names: impl IntoIterator<Item = impl Into<String>>) -> Schema {
    Schema::string().enumerate(names.into_iter().map(Into::into).collect::<Vec<String>>())
}

fn moment() -> Schema {
    Schema::any_of([Schema::integer(), Schema::string()])
}

fn point() -> Schema {
    Schema::array(Schema::number())
}

fn clips() -> Schema {
    Schema::array(Schema::any_of([Schema::string(), Schema::integer()]))
}

fn clip() -> Schema {
    Schema::any_of([Schema::string(), Schema::integer()])
}

fn stroke() -> Schema {
    Schema::object()
        .param("color", Schema::string())
        .param("width", Schema::number())
}

fn area() -> Schema {
    choice(std::iter::once("whole").chain(SHAPES.names()))
}

fn field(tool: Tool, name: &str) -> Schema {
    match (tool, name) {
        (Tool::Sound, "by" | "lufs") => Schema::number(),
        (Tool::Sound, "under") => clips(),
        (Tool::Sound, "under_layers") => Schema::array(Schema::integer()),
        (Tool::Sound, "shape") => choice(FADE_SHAPES.names()),
        (Tool::Effects, "slot" | "to") => Schema::integer(),
        (Tool::Effects, "effect") => choice(rikka_assist_effects::names()),
        (Tool::Markers, "color") => choice(MARKER_COLORS.names()),
        (Tool::Markers, "marker") => Schema::integer(),
        (Tool::Animate, "kind") => choice(
            ["none"]
                .into_iter()
                .chain(ANIMATIONS.names())
                .chain(LOOPS.names()),
        ),
        (Tool::Animate, "way") => choice(["in", "out", "loop"]),
        (Tool::Animate, "letters") => Schema::any_of([Schema::boolean(), Schema::number()]),
        (Tool::Animate, "keys") => Schema::array(
            Schema::object()
                .param("at", moment())
                .optional("value", Schema::any())
                .optional("ease", choice(INTERPOLATIONS.names())),
        ),
        (Tool::Transitions, "kind") => choice(TRANSITIONS.names()),
        (Tool::Transitions, "align") => choice(ALIGNMENTS.names()),
        (Tool::Items, "from" | "to") => point(),
        (Tool::Items, "lines") => Schema::array(
            Schema::object()
                .param("text", Schema::string())
                .param("from", moment())
                .param("to", moment()),
        ),
        (Tool::Items, "outlines") => Schema::array(stroke()),
        (Tool::Items, "stroke") => Schema::any_of([stroke(), choice(["none"])]),
        (Tool::Items, "shadow") => Schema::object()
            .param("color", Schema::string())
            .optional("offset", point())
            .optional("blur", Schema::number()),
        (Tool::Items, "band") => Schema::object()
            .param("color", Schema::string())
            .optional("padding", Schema::number())
            .optional("radius", Schema::number()),
        (Tool::Items, "wrap") => Schema::integer(),
        (Tool::Items, "area") => area(),
        (Tool::Items, "shape") => choice(SHAPES.names()),
        (Tool::Items, "align") => choice(ALIGNS.names()),
        (Tool::Items, "weight" | "sides" | "points" | "layer") => Schema::integer(),
        (Tool::Items, "effect") => choice(rikka_assist_effects::names()),
        (_, "clips") => clips(),
        (_, "clip") => clip(),
        (_, "at" | "until" | "to" | "from") => moment(),
        (_, "by" | "length" | "fade_in" | "fade_out" | "ramp") => moment(),
        (_, "layer" | "layers") => Schema::integer(),
        (_, "edge") => choice(EDGES.names()),
        (_, "placing") => choice(PLACINGS.names()),
        (_, "direction") => choice(DIRECTIONS.names()),
        (_, "ease") => choice(EASINGS.names()),
        (_, "position" | "anchor" | "interest") => point(),
        (_, "params") => Schema::object(),
        (_, "excerpts") => Schema::array(
            Schema::object()
                .param("media", Schema::string())
                .optional("from", moment())
                .optional("to", moment())
                .optional("streams", choice(STREAMS.names())),
        ),
        (_, "spans") => Schema::array(
            Schema::object()
                .param("from", moment())
                .param("to", moment()),
        ),
        (
            _,
            "shown" | "locked" | "ripple" | "alone" | "italic" | "arrow" | "invert" | "three_d"
            | "flip_horizontal" | "flip_vertical" | "mute" | "sound" | "on" | "reverse",
        ) => Schema::boolean(),
        (_, "text" | "font" | "name" | "note" | "property" | "color" | "fill" | "tint") => {
            Schema::string()
        }
        _ => Schema::number(),
    }
}

fn steps(tool: Tool, ops: &tables::Ops) -> Schema {
    tables::fields(ops).into_iter().fold(
        Schema::object().param("op", choice(tables::names(ops))),
        |step, name| step.optional(name, field(tool, name)),
    )
}

fn reading(tool: Tool) -> Reading {
    match tool {
        Tool::Project => parse::project,
        Tool::Media => parse::media,
        Tool::Shots => parse::shots,
        Tool::Listen => parse::listen,
        Tool::View => parse::view,
        Tool::Edit => parse::edit,
        Tool::Items => parse::items,
        Tool::Effects => parse::effects,
        Tool::Animate => parse::animate,
        Tool::Transitions => parse::transitions,
        Tool::Sound => parse::sound,
        Tool::Markers => parse::markers,
        Tool::Settings => parse::settings,
        Tool::History => parse::history,
        Tool::Save => parse::save,
        Tool::Open => parse::open,
        Tool::New => parse::new,
        Tool::Export => parse::export,
    }
}

fn ops(tool: Tool) -> Option<&'static tables::Ops> {
    Some(match tool {
        Tool::Edit => tables::EDITS,
        Tool::Items => tables::ITEMS,
        Tool::Effects => tables::EFFECTS,
        Tool::Animate => tables::ANIMATIONS,
        Tool::Transitions => tables::TRANSITIONS,
        Tool::Sound => tables::SOUNDS,
        Tool::Markers => tables::MARKERS,
        _ => return None,
    })
}

pub fn order(tool: &str, input: Value) -> std::result::Result<Order, String> {
    let known = rikka_assist::tool_named("Video Editor", &Tool::ALL, Tool::stem, tool)?;
    reading(known)(input)
}

pub(crate) fn declarations(prepared: &Prepared) -> Result<Vec<rikka_tool::Tool>> {
    let facts = prepared.facts();
    prepared.declarations(&Tool::ALL, |tool, prompt, declared| {
        schema(tool, declared, &ToolDescriber { prompt, facts })
    })
}

pub(crate) fn declare(prepared: &Prepared, host: &Arc<dyn ToolHost>) -> Result<Vec<Function>> {
    Ok(declarations(prepared)?
        .into_iter()
        .zip(Tool::ALL)
        .map(|(declared, tool)| {
            rikka_assist::function(declared, reading(tool), Arc::clone(host), |host, order| {
                host.handle(order)
            })
        })
        .collect())
}

fn params(
    tool: ToolBuilder,
    described: &ToolDescriber<'_>,
    required: &[(&str, Schema)],
    optional: &[(&str, Schema)],
) -> Result<ToolBuilder> {
    let mut tool = tool;
    for (name, schema) in required {
        tool = tool.param(*name, described.describe(name, schema.clone())?);
    }
    for (name, schema) in optional {
        tool = tool
            .param(*name, described.describe(name, schema.clone())?)
            .optional(*name);
    }
    Ok(tool)
}

fn schema(kind: Tool, tool: ToolBuilder, described: &ToolDescriber<'_>) -> Result<ToolBuilder> {
    if let Some(ops) = ops(kind) {
        return params(
            tool,
            described,
            &[
                ("name", Schema::string()),
                ("steps", Schema::array(steps(kind, ops))),
            ],
            &[],
        );
    }
    let source = || Schema::string();
    match kind {
        Tool::Project => params(
            tool,
            described,
            &[],
            &[("clip", clip()), ("from", moment()), ("to", moment())],
        ),
        Tool::Media => params(
            tool,
            described,
            &[],
            &[("paths", Schema::array(Schema::string()))],
        ),
        Tool::Shots => params(
            tool,
            described,
            &[("media", Schema::string())],
            &[("sheet", Schema::boolean()), ("width", Schema::integer())],
        ),
        Tool::Listen => params(
            tool,
            described,
            &[],
            &[
                ("source", source()),
                ("from", moment()),
                ("to", moment()),
                ("silence", Schema::number()),
                ("shortest", moment()),
                ("beats", Schema::boolean()),
                ("curve", Schema::integer()),
            ],
        ),
        Tool::View => params(
            tool,
            described,
            &[],
            &[
                ("source", source()),
                ("at", Schema::array(moment())),
                ("from", moment()),
                ("to", moment()),
                ("count", Schema::integer()),
                ("cuts", Schema::boolean()),
                ("width", Schema::integer()),
            ],
        ),
        Tool::Settings => params(
            tool,
            described,
            &[("name", Schema::string())],
            &[
                ("width", Schema::integer()),
                ("height", Schema::integer()),
                ("fps", Schema::number()),
            ],
        ),
        Tool::History => params(
            tool,
            described,
            &[("action", choice(["undo", "redo"]))],
            &[("steps", Schema::integer())],
        ),
        Tool::Save => params(tool, described, &[], &[("path", Schema::string())]),
        Tool::Open => params(
            tool,
            described,
            &[("path", Schema::string())],
            &[("discard", Schema::boolean())],
        ),
        Tool::New => params(tool, described, &[], &[("discard", Schema::boolean())]),
        _ => params(
            tool,
            described,
            &[],
            &[
                ("target", choice(TARGETS.names())),
                ("quality", choice(QUALITIES.names())),
                ("path", Schema::string()),
                ("range", choice(["all", "marks"])),
                ("from", moment()),
                ("to", moment()),
                ("at", moment()),
                ("short_side", Schema::integer()),
                ("overwrite", Schema::boolean()),
            ],
        ),
    }
}
