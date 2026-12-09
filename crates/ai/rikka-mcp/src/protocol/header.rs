use std::collections::HashSet;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Map, Value};

const KEYWORD: &str = "x-mcp-header";
const PREFIX: &str = "Mcp-Param-";
const SENTINEL_START: &str = "=?base64?";
const SENTINEL_END: &str = "?=";
const TOKEN_SYMBOLS: &str = "!#$%&'*+-.^_`|~";
const DATA_KEYWORDS: [&str; 4] = ["const", "default", "enum", "examples"];
const PRIMITIVES: [&str; 3] = ["string", "integer", "boolean"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParamHeader {
    name: String,
    path: Vec<String>,
}

impl ParamHeader {
    #[must_use]
    pub fn header_name(&self) -> String {
        format!("{PREFIX}{}", self.name)
    }

    #[must_use]
    pub fn value(&self, arguments: &Map<String, Value>) -> Option<String> {
        let (first, rest) = self.path.split_first()?;
        let mut value = arguments.get(first)?;
        for step in rest {
            value = value.get(step)?;
        }
        let text = match value {
            Value::String(text) => text.clone(),
            Value::Bool(flag) => flag.to_string(),
            Value::Number(number) => number.to_string(),
            _ => return None,
        };
        Some(header_value(&text))
    }
}

#[must_use]
pub fn header_value(text: &str) -> String {
    let visible = text
        .bytes()
        .all(|byte| byte == b'\t' || (0x20..=0x7e).contains(&byte));
    let sentinel = text.starts_with(SENTINEL_START) && text.ends_with(SENTINEL_END);
    match visible && text.trim() == text && !sentinel {
        true => text.to_owned(),
        false => format!("{SENTINEL_START}{}{SENTINEL_END}", STANDARD.encode(text)),
    }
}

pub fn param_headers(schema: &Map<String, Value>) -> Result<Vec<ParamHeader>, String> {
    let mut found = Vec::new();
    inspect(schema, &mut Vec::new(), true, &mut found)?;
    let mut seen = HashSet::new();
    for header in &found {
        if !seen.insert(header.name.to_ascii_lowercase()) {
            return Err(format!("{KEYWORD} \"{}\" is declared twice", header.name));
        }
    }
    Ok(found)
}

fn inspect(
    schema: &Map<String, Value>,
    path: &mut Vec<String>,
    reachable: bool,
    found: &mut Vec<ParamHeader>,
) -> Result<(), String> {
    for (key, value) in schema {
        match key.as_str() {
            KEYWORD => found.push(declared(schema, value, path, reachable)?),
            "properties" => {
                let Some(properties) = value.as_object() else {
                    continue;
                };
                for (property, child) in properties {
                    if let Some(child) = child.as_object() {
                        path.push(property.clone());
                        inspect(child, path, reachable, found)?;
                        path.pop();
                    }
                }
            }
            data if DATA_KEYWORDS.contains(&data) => {}
            _ => unreachable_within(value, path, found)?,
        }
    }
    Ok(())
}

fn declared(
    schema: &Map<String, Value>,
    value: &Value,
    path: &[String],
    reachable: bool,
) -> Result<ParamHeader, String> {
    if !reachable || path.is_empty() {
        return Err(format!(
            "{KEYWORD} marks a schema no argument property reaches"
        ));
    }
    let name = value
        .as_str()
        .filter(|name| is_token(name))
        .ok_or_else(|| format!("{KEYWORD} of {} is not a header name", path.join(".")))?;
    let kind = schema.get("type").and_then(Value::as_str);
    if !kind.is_some_and(|kind| PRIMITIVES.contains(&kind)) {
        return Err(format!(
            "{KEYWORD} \"{name}\" marks {}, which is no string, integer or boolean",
            path.join(".")
        ));
    }
    Ok(ParamHeader {
        name: name.to_owned(),
        path: path.to_vec(),
    })
}

fn unreachable_within(
    value: &Value,
    path: &mut Vec<String>,
    found: &mut Vec<ParamHeader>,
) -> Result<(), String> {
    match value {
        Value::Object(object) => inspect(object, path, false, found),
        Value::Array(items) => items
            .iter()
            .try_for_each(|item| unreachable_within(item, path, found)),
        _ => Ok(()),
    }
}

fn is_token(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|letter| letter.is_ascii_alphanumeric() || TOKEN_SYMBOLS.contains(letter))
}
