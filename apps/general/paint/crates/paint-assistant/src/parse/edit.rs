use rikka_assist_steps::{Fields, change_name, steps};
use serde::Deserialize;
use serde_json::Value as Json;

use super::{adjust, canvas, draw, layer, object, read, select, view_order};
use crate::order::{Change, EditOrder, Order, Request, Step};
use crate::steps::STEPS;
use rikka_assist_steps::Parsed;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EditArgs {
    #[serde(default)]
    document: Option<String>,
    name: String,
    steps: Json,
    #[serde(default)]
    view: Option<Json>,
}

pub(crate) fn edit(input: Json) -> Parsed<Order> {
    let args: EditArgs = read(input)?;
    let view = match args.view {
        None | Some(Json::Null | Json::Bool(false)) => None,
        Some(Json::Bool(true)) => Some(view_order(Json::Object(Default::default()))?),
        Some(view) => Some(view_order(view).map_err(|error| format!("`view`: {error}"))?),
    };
    Ok(Order {
        document: args.document,
        request: Request::Edit(EditOrder {
            name: change_name(&args.name)?,
            steps: steps(args.steps, STEPS, step)?,
            view,
        }),
    })
}

fn step(fields: &mut Fields) -> Parsed<Step> {
    let op = STEPS
        .iter()
        .map(rikka_assist_steps::Op::name)
        .find(|op| *op == fields.what())
        .unwrap_or_default();
    let (family, kind) = op.split_once('.').unwrap_or((op, ""));
    let change = match family {
        "layer" => Change::Layer(layer::step(kind, fields)?),
        "draw" => Change::Draw(draw::step(kind, fields)?),
        "object" => Change::Object(object::step(kind, fields)?),
        "select" => Change::Select(select::step(kind, fields)?),
        "canvas" => Change::Canvas(canvas::step(kind, fields)?),
        _ => Change::Adjust(adjust::step(fields)?),
    };
    Ok(Step { op, change })
}
