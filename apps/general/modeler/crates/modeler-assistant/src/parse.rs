use std::path::Path;

use modeler_edit::Step;
use rikka_assist_steps::{Parsed, absolute, change_name, steps};
use rikka_tool::Value;
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::order::{Edit, Order, ViewOrder};
use crate::steps::STEPS;
use crate::tool::Tool;

fn read<T: DeserializeOwned>(mut input: Value) -> Parsed<T> {
    if let Value::Object(fields) = &mut input {
        fields.retain(|_, value| !value.is_null());
    }
    serde_json::from_value(input).map_err(|error| format!("invalid arguments: {error}"))
}

fn is_absolute(path: &Path) -> Parsed<()> {
    absolute(&path.to_string_lossy()).map(|_| ())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EditArgs {
    name: String,
    steps: Value,
    view: Option<Value>,
}

fn edit(input: Value) -> Parsed<Order> {
    let args: EditArgs = read(input)?;
    let view = match args.view {
        None | Some(Value::Bool(false)) => None,
        Some(Value::Bool(true)) => Some(ViewOrder::default()),
        Some(view) => Some(read(view).map_err(|error| format!("`view`: {error}"))?),
    };
    let steps = steps(args.steps, STEPS, |fields| {
        let name = fields.what().to_owned();
        Step::read(&name, fields.rest())
    })?;
    Ok(Order::Edit(Box::new(Edit {
        name: change_name(&args.name)?,
        steps,
        view,
    })))
}

pub(crate) fn reading(tool: Tool) -> fn(Value) -> Parsed<Order> {
    match tool {
        Tool::Model => |input| read(input).map(Order::Model),
        Tool::Measure => |input| read(input).map(|order| Order::Measure(Box::new(order))),
        Tool::View => |input| read(input).map(|order| Order::View(Box::new(order))),
        Tool::Check => |input| read(input).map(Order::Check),
        Tool::Edit => edit,
        Tool::Reference => |input| {
            let order: crate::order::ReferenceOrder = read(input)?;
            order.path.as_deref().map(is_absolute).transpose()?;
            Ok(Order::Reference(order))
        },
        Tool::History => |input| read(input).map(Order::History),
        Tool::New => |input| {
            let order: crate::order::NewOrder = read(input)?;
            is_absolute(&order.path)?;
            Ok(Order::New(order))
        },
        Tool::Open => |input| {
            let order: crate::order::OpenOrder = read(input)?;
            is_absolute(&order.path)?;
            Ok(Order::Open(order))
        },
        Tool::Save => |input| {
            let order: crate::order::SaveOrder = read(input)?;
            order.path.as_deref().map(is_absolute).transpose()?;
            Ok(Order::Save(order))
        },
        Tool::Export => |input| {
            let order: crate::order::ExportOrder = read(input)?;
            is_absolute(&order.path)?;
            Ok(Order::Export(order))
        },
    }
}

/// Reads a call of the tool with this stem.
pub fn order(tool: &str, input: Value) -> Result<Order, String> {
    let known = rikka_assist::tool_named("Modeler", &Tool::ALL, Tool::stem, tool)?;
    reading(known)(input)
}
