use std::time::Duration;

use serde_json::Value;

use crate::error::{Error, Result};

const SUCCESS: i64 = 0;

pub(crate) trait Fields {
    fn at(&self, key: &str) -> &Value;
    fn text(&self, key: &str) -> String;
    fn number(&self, key: &str) -> u64;
    fn signed(&self, key: &str) -> i64;
    fn decimal(&self, key: &str) -> f64;
    fn flag(&self, key: &str) -> bool;
    fn items(&self, key: &str) -> &[Value];
    fn seconds(&self, key: &str) -> Duration;
    fn path(&self, keys: &[&str]) -> &Value;
}

static NULL: Value = Value::Null;

impl Fields for Value {
    fn at(&self, key: &str) -> &Value {
        self.get(key).unwrap_or(&NULL)
    }

    fn text(&self, key: &str) -> String {
        text(self.at(key))
    }

    fn number(&self, key: &str) -> u64 {
        number(self.at(key))
    }

    fn signed(&self, key: &str) -> i64 {
        match self.at(key) {
            Value::Number(number) => number
                .as_i64()
                .or_else(|| number.as_f64().map(|value| value as i64))
                .unwrap_or_default(),
            Value::String(text) => text.trim().parse().unwrap_or_default(),
            Value::Bool(flag) => i64::from(*flag),
            _ => 0,
        }
    }

    fn decimal(&self, key: &str) -> f64 {
        match self.at(key) {
            Value::Number(number) => number.as_f64().unwrap_or_default(),
            Value::String(text) => text.trim().parse().unwrap_or_default(),
            _ => 0.0,
        }
    }

    fn flag(&self, key: &str) -> bool {
        match self.at(key) {
            Value::Bool(flag) => *flag,
            Value::Number(number) => number.as_i64().is_some_and(|value| value != 0),
            Value::String(text) => matches!(text.as_str(), "1" | "true"),
            _ => false,
        }
    }

    fn items(&self, key: &str) -> &[Value] {
        self.at(key).as_array().map_or(&[], Vec::as_slice)
    }

    fn seconds(&self, key: &str) -> Duration {
        Duration::from_secs(self.number(key))
    }

    fn path(&self, keys: &[&str]) -> &Value {
        keys.iter().fold(self, |value, key| value.at(key))
    }
}

pub(crate) fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        _ => String::new(),
    }
}

pub(crate) fn number(value: &Value) -> u64 {
    match value {
        Value::Number(number) => number
            .as_u64()
            .or_else(|| {
                number
                    .as_f64()
                    .filter(|value| *value >= 0.0)
                    .map(|value| value as u64)
            })
            .unwrap_or_default(),
        Value::String(text) => text.trim().parse().unwrap_or_default(),
        Value::Bool(flag) => u64::from(*flag),
        _ => 0,
    }
}

pub(crate) fn optional(text: String) -> Option<String> {
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

pub fn envelope(body: &Value) -> Result<&Value> {
    let code = body.signed("code");
    if code != SUCCESS {
        let message = match body.text("message") {
            message if message.is_empty() => body.text("msg"),
            message => message,
        };
        return Err(Error::from_code(code, &message));
    }
    Ok(match body.get("data") {
        Some(Value::Null) | None => body.get("result").unwrap_or(&NULL),
        Some(data) => data,
    })
}

pub fn parse_body(body: &str) -> Result<Value> {
    serde_json::from_str(body).map_err(Error::unreadable)
}

#[must_use]
pub fn picture(url: &str) -> String {
    let url = url.trim();
    if url.is_empty() {
        return String::new();
    }
    if let Some(rest) = url.strip_prefix("//") {
        return format!("https://{rest}");
    }
    if let Some(rest) = url.strip_prefix("http://") {
        return format!("https://{rest}");
    }
    url.to_owned()
}

#[must_use]
pub fn sized_picture(url: &str, width: u32, height: u32) -> String {
    let url = picture(url);
    let resizable = url.contains(".hdslb.com/bfs/") || url.contains(".biliimg.com/bfs/");
    if !resizable || url.contains('@') {
        return url;
    }
    match height {
        0 => format!("{url}@{width}w.webp"),
        height => format!("{url}@{width}w_{height}h_1c.webp"),
    }
}

pub(crate) fn clock(text: &str) -> Duration {
    let seconds = text
        .split(':')
        .map(|part| part.trim().parse::<u64>().unwrap_or_default())
        .fold(0, |total, part| total * 60 + part);
    Duration::from_secs(seconds)
}

pub(crate) fn plain(html: &str) -> String {
    let mut out = String::new();
    for token in rikka_html::tokens(html) {
        if let rikka_html::Token::Text(text) = token {
            out.push_str(&text);
        }
    }
    out
}
