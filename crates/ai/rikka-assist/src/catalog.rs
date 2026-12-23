use rikka_mcp::protocol::Tool;
use rikka_tool::Function;
use serde_json::{Map, Value, json};

use crate::effect::Effect;
use crate::error::Error;
use crate::guide::GUIDE;
use crate::offering::Offering;

pub(crate) const GIST: &str = "sh.rikka/gist";

pub(crate) const WINDOW: &str = "window";

pub(crate) const WINDOWS: &str = "Windows";

pub(crate) const DOCUMENTS: &str = "Documents";

const WINDOW_SAID: &str = "Window name from the Windows tool; the window used last when omitted.";

const WINDOWS_SAID: &str = "Lists this app's open windows by name, the one used last first. Every other tool works that window unless given another `window`.";

#[must_use]
pub fn exposed(kit: &str, tool: &str) -> String {
    format!("{kit}_{tool}")
}

pub(crate) fn listed<'a>(
    offering: &Offering,
    declared: impl IntoIterator<Item = &'a rikka_tool::Tool>,
) -> Vec<Tool> {
    declared
        .into_iter()
        .map(|tool| {
            offered(
                offering,
                tool.name(),
                tool.description(),
                windowed(tool.schema()),
                offering.effect_of(tool.name()),
            )
        })
        .chain((!offering.handbook().is_empty()).then(|| {
            offered(
                offering,
                GUIDE,
                &offering.handbook().description(),
                offering.handbook().schema(),
                Some(Effect::ReadOnly),
            )
        }))
        .chain(std::iter::once(offered(
            offering,
            WINDOWS,
            WINDOWS_SAID,
            json!({ "type": "object", "properties": {} }),
            Some(Effect::ReadOnly),
        )))
        .collect()
}

pub(crate) fn local<'a>(offering: &Offering, name: &'a str) -> Option<&'a str> {
    name.strip_prefix(offering.kit())?.strip_prefix('_')
}

pub(crate) fn unwindowed(function: &Function) -> Result<(), Error> {
    let refused = |reason| Error::Unofferable {
        tool: function.name().to_owned(),
        reason,
    };
    if function.name() == WINDOWS {
        return Err(refused("the name is kept for listing windows"));
    }
    if function.name() == DOCUMENTS {
        return Err(refused("the name is kept for the app's host"));
    }
    if function.name() == GUIDE {
        return Err(refused("the name is kept for the reference"));
    }
    if function.tool().schema()["properties"].get(WINDOW).is_some() {
        return Err(refused("the `window` input is kept for choosing a window"));
    }
    Ok(())
}

pub(crate) fn taken_window(input: &mut Map<String, Value>) -> Option<String> {
    match input.remove(WINDOW)? {
        Value::String(name) => Some(name),
        _ => None,
    }
}

pub(crate) fn gist_paths(tool: &Tool) -> Vec<String> {
    tool.meta
        .as_ref()
        .and_then(|meta| meta.get(GIST))
        .and_then(Value::as_array)
        .map(|paths| {
            paths
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

fn offered(
    offering: &Offering,
    local: &str,
    description: &str,
    schema: Value,
    effect: Option<Effect>,
) -> Tool {
    let gist = offering.gist_of(local);
    Tool {
        name: exposed(offering.kit(), local),
        title: Some(local.to_owned()),
        description: Some(description.to_owned()),
        input_schema: match schema {
            Value::Object(schema) => schema,
            _ => Map::new(),
        },
        output_schema: None,
        annotations: effect.map(|effect| effect.annotations(local)),
        meta: (!gist.is_empty()).then(|| {
            let mut meta = Map::new();
            meta.insert(GIST.to_owned(), json!(gist));
            meta
        }),
    }
}

fn windowed(schema: &Value) -> Value {
    let mut schema = schema.clone();
    if let Some(declared) = schema.as_object_mut() {
        let properties = declared.entry("properties").or_insert_with(|| json!({}));
        if let Some(properties) = properties.as_object_mut() {
            properties.insert(
                WINDOW.to_owned(),
                json!({ "type": "string", "description": WINDOW_SAID }),
            );
        }
    }
    schema
}
