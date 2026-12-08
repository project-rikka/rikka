use std::fmt::Write;

use browser_devtools::{Grip, ObjectGrip};
use rikka_app::prelude::*;
use rikka_theme::Token;
use serde_json::Value;

use crate::widgets::CODE_SIZE;

const SHORT_ITEMS: usize = 3;
const LONG_ITEMS: usize = 10;
const MAX_STRING: usize = 300;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Tiny,
    Short,
    Long,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Rep {
    text: String,
    spans: Vec<(std::ops::Range<usize>, Token)>,
}

impl Rep {
    fn push(&mut self, part: &str, token: Option<Token>) {
        let start = self.text.len();
        self.text.push_str(part);
        if let Some(token) = token {
            self.spans.push((start..self.text.len(), token));
        }
    }

    fn plain(&mut self, part: &str) {
        self.push(part, None);
    }

    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    pub(crate) fn view(&self) -> RichText {
        let syntax = theme().syntax();
        let spans: Vec<TextSpan> = self
            .spans
            .iter()
            .map(|(range, token)| TextSpan::new(range.clone()).color(syntax.color(*token)))
            .collect();
        rich_text(self.text.clone())
            .spans(spans)
            .family(Family::Monospace)
            .text_size(CODE_SIZE)
    }
}

pub(crate) fn render(grip: &Grip, mode: Mode) -> Rep {
    let mut rep = Rep::default();
    write_grip(&mut rep, grip, mode, true);
    rep
}

pub(crate) fn render_argument(grip: &Grip) -> Rep {
    let mut rep = Rep::default();
    match grip {
        Grip::String(text) => rep.plain(text.initial()),
        grip => write_grip(&mut rep, grip, Mode::Short, true),
    }
    rep
}

fn clip(text: &str, limit: usize) -> String {
    match text.char_indices().nth(limit) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_owned(),
    }
}

fn quoted(text: &str, limit: usize) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for character in clip(text, limit).chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            '\\' => out.push_str("\\\\"),
            character => out.push(character),
        }
    }
    out.push('"');
    out
}

fn number(value: f64) -> String {
    match value.fract() == 0.0 && value.abs() < 1e21 {
        true => format!("{}", value as i64),
        false => format!("{value}"),
    }
}

pub(crate) fn write_grip(rep: &mut Rep, grip: &Grip, mode: Mode, top: bool) {
    match grip {
        Grip::Undefined => rep.push("undefined", Some(Token::Comment)),
        Grip::Null => rep.push("null", Some(Token::Comment)),
        Grip::Boolean(flag) => rep.push(if *flag { "true" } else { "false" }, Some(Token::Keyword)),
        Grip::Number(value) => rep.push(&number(*value), Some(Token::Number)),
        Grip::NaN => rep.push("NaN", Some(Token::Number)),
        Grip::Infinity => rep.push("Infinity", Some(Token::Number)),
        Grip::NegativeInfinity => rep.push("-Infinity", Some(Token::Number)),
        Grip::NegativeZero => rep.push("-0", Some(Token::Number)),
        Grip::BigInt(text) => rep.push(&format!("{text}n"), Some(Token::Number)),
        Grip::String(text) => {
            let limit = match mode {
                Mode::Long => usize::MAX,
                _ => MAX_STRING,
            };
            let mut shown = quoted(text.initial(), limit);
            if !text.is_complete() {
                shown.pop();
                shown.push_str("…\"");
            }
            rep.push(&shown, Some(Token::String));
        }
        Grip::Symbol { name } => {
            rep.push("Symbol(", Some(Token::Type));
            rep.push(name.as_deref().unwrap_or_default(), Some(Token::String));
            rep.push(")", Some(Token::Type));
        }
        Grip::MapEntry { key, value } => {
            write_grip(rep, key, Mode::Tiny, false);
            rep.plain(" → ");
            write_grip(rep, value, Mode::Tiny, false);
        }
        Grip::Object(object) => write_object(rep, object, mode, top),
    }
}

fn grip_of(value: &Value) -> Grip {
    Grip::from_value(value)
}

fn write_object(rep: &mut Rep, object: &ObjectGrip, mode: Mode, top: bool) {
    let class = object.class.as_str();
    if class == "Function" || object.raw.get("parameterNames").is_some() {
        write_function(rep, object, mode);
        return;
    }
    match class {
        "RegExp" => {
            let shown = object
                .raw
                .get("displayString")
                .map(grip_of)
                .and_then(|grip| match grip {
                    Grip::String(text) => Some(text.initial().to_owned()),
                    _ => None,
                })
                .unwrap_or_else(|| "/…/".to_owned());
            rep.push(&shown, Some(Token::String));
            return;
        }
        "Date" => {
            rep.push("Date ", Some(Token::Type));
            let stamp =
                object
                    .preview_field("timestamp")
                    .map(grip_of)
                    .and_then(|grip| match grip {
                        Grip::Number(stamp) => Some(stamp),
                        _ => None,
                    });
            match stamp.and_then(|stamp| jiff::Timestamp::from_millisecond(stamp as i64).ok()) {
                Some(stamp) => rep.push(&stamp.to_string(), Some(Token::String)),
                None => rep.push("Invalid Date", Some(Token::Error)),
            }
            return;
        }
        _ => {}
    }
    match object.preview_kind() {
        Some("ArrayLike") => write_array(rep, object, mode),
        Some("MapLike") => write_map(rep, object, mode),
        Some("Error") => write_error(rep, object, mode),
        Some("DOMNode") => write_node(rep, object, mode),
        Some("DOMEvent") => write_event(rep, object, mode),
        Some("ObjectWithURL") => {
            rep.push(class, Some(Token::Type));
            if let Some(url) = object.preview_field("url") {
                rep.plain(" ");
                if let Grip::String(url) = grip_of(url) {
                    rep.push(url.initial(), Some(Token::String));
                }
            }
        }
        Some("ObjectWithText") => {
            rep.push(class, Some(Token::Type));
            if let Some(Grip::String(shown)) = object.preview_field("text").map(grip_of) {
                rep.plain(" ");
                rep.push(&quoted(shown.initial(), MAX_STRING), Some(Token::String));
            }
        }
        _ => write_plain_object(rep, object, mode, top),
    }
}

fn write_function(rep: &mut Rep, object: &ObjectGrip, mode: Mode) {
    let name = object
        .text("displayName")
        .or_else(|| object.text("name"))
        .unwrap_or_default();
    let parameters: Vec<&str> = object
        .raw
        .get("parameterNames")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    if mode != Mode::Tiny {
        let mut prefix = String::new();
        if object.raw.get("isAsync").and_then(Value::as_bool) == Some(true) {
            prefix.push_str("async ");
        }
        prefix.push_str("function");
        if object.raw.get("isGenerator").and_then(Value::as_bool) == Some(true) {
            prefix.push('*');
        }
        prefix.push(' ');
        rep.push(&prefix, Some(Token::Keyword));
    }
    rep.push(
        if name.is_empty() { "<anonymous>" } else { name },
        Some(Token::Function),
    );
    rep.plain("(");
    rep.push(&parameters.join(", "), Some(Token::Parameter));
    rep.plain(")");
}

fn items_limit(mode: Mode) -> usize {
    match mode {
        Mode::Tiny => 0,
        Mode::Short => SHORT_ITEMS,
        Mode::Long => LONG_ITEMS,
    }
}

fn write_array(rep: &mut Rep, object: &ObjectGrip, mode: Mode) {
    let length = object
        .preview_field("length")
        .and_then(Value::as_u64)
        .unwrap_or_default();
    let class = object.class.as_str();
    if mode == Mode::Tiny {
        rep.push(class, Some(Token::Type));
        rep.plain(&format!("({length})"));
        return;
    }
    if class != "Array" {
        rep.push(class, Some(Token::Type));
        rep.plain(" ");
    } else if length > 0 {
        rep.push(&format!("Array({length})"), Some(Token::Type));
        rep.plain(" ");
    }
    rep.plain("[ ");
    let items = object
        .preview_field("items")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let limit = items_limit(mode);
    for (at, item) in items.iter().take(limit).enumerate() {
        if at > 0 {
            rep.plain(", ");
        }
        match item {
            Value::Null => rep.push("<empty>", Some(Token::Comment)),
            item => write_grip(rep, &grip_of(item), Mode::Tiny, false),
        }
    }
    if length as usize > limit.min(items.len()) {
        if !items.is_empty() && limit > 0 {
            rep.plain(", ");
        }
        rep.push("…", Some(Token::Comment));
    }
    rep.plain(" ]");
}

fn write_map(rep: &mut Rep, object: &ObjectGrip, mode: Mode) {
    let size = object
        .preview_field("size")
        .and_then(Value::as_u64)
        .unwrap_or_default();
    rep.push(&format!("{}({size})", object.class), Some(Token::Type));
    if mode == Mode::Tiny {
        return;
    }
    rep.plain(" { ");
    let entries = object
        .preview_field("entries")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let limit = items_limit(mode);
    for (at, entry) in entries.iter().take(limit).enumerate() {
        if at > 0 {
            rep.plain(", ");
        }
        if let Some(pair) = entry.as_array() {
            if let Some(key) = pair.first() {
                write_grip(rep, &grip_of(key), Mode::Tiny, false);
            }
            if let Some(value) = pair.get(1) {
                rep.plain(" → ");
                write_grip(rep, &grip_of(value), Mode::Tiny, false);
            }
        }
    }
    if size as usize > limit.min(entries.len()) {
        rep.push(", …", Some(Token::Comment));
    }
    rep.plain(" }");
}

fn grip_text(value: Option<&Value>) -> String {
    match value.map(grip_of) {
        Some(Grip::String(text)) => text.initial().to_owned(),
        Some(Grip::Number(value)) => number(value),
        _ => String::new(),
    }
}

fn write_error(rep: &mut Rep, object: &ObjectGrip, mode: Mode) {
    let name = grip_text(object.preview_field("name"));
    let message = grip_text(object.preview_field("message"));
    let name = if name.is_empty() {
        object.class.clone()
    } else {
        name
    };
    rep.push(&name, Some(Token::Error));
    if !message.is_empty() {
        rep.push(": ", Some(Token::Error));
        rep.push(&message, Some(Token::Error));
    }
    if mode == Mode::Long {
        let stack = grip_text(object.preview_field("stack"));
        if !stack.is_empty() {
            rep.plain("\n");
            rep.push(stack.trim_end(), Some(Token::Comment));
        }
    }
}

fn write_node(rep: &mut Rep, object: &ObjectGrip, mode: Mode) {
    let node_type = object
        .preview_field("nodeType")
        .and_then(Value::as_u64)
        .unwrap_or(1);
    let name = object
        .preview_field("nodeName")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    match node_type {
        3 => {
            rep.push("#text", Some(Token::Tag));
            let content = grip_text(object.preview_field("textContent"));
            if mode != Mode::Tiny {
                rep.plain(" ");
                rep.push(&quoted(&content, 50), Some(Token::String));
            }
        }
        8 => {
            let content = grip_text(object.preview_field("textContent"));
            rep.push(
                &format!("<!-- {} -->", clip(&content, 50)),
                Some(Token::Comment),
            );
        }
        9 => {
            rep.push(&object.class, Some(Token::Type));
            let location = grip_text(object.preview_field("location"));
            if !location.is_empty() {
                rep.plain(" ");
                rep.push(&location, Some(Token::String));
            }
        }
        _ => {
            rep.push("<", Some(Token::Tag));
            rep.push(&name.to_lowercase(), Some(Token::Tag));
            let attributes = object
                .preview_field("attributes")
                .and_then(Value::as_object);
            if mode != Mode::Tiny {
                for (attribute, value) in attributes.into_iter().flatten() {
                    rep.plain(" ");
                    rep.push(attribute, Some(Token::Attribute));
                    rep.plain("=");
                    rep.push(&quoted(&grip_text(Some(value)), 50), Some(Token::String));
                }
            } else if let Some(id) = attributes.and_then(|attributes| attributes.get("id")) {
                rep.push(&format!("#{}", grip_text(Some(id))), Some(Token::Attribute));
            }
            rep.push(">", Some(Token::Tag));
        }
    }
}

fn write_event(rep: &mut Rep, object: &ObjectGrip, mode: Mode) {
    let kind = object
        .preview_field("type")
        .and_then(Value::as_str)
        .unwrap_or("event");
    rep.push(kind, Some(Token::Type));
    if mode == Mode::Tiny {
        return;
    }
    rep.plain(" { ");
    if let Some(target) = object.preview_field("target") {
        rep.push("target", Some(Token::Property));
        rep.plain(": ");
        write_grip(rep, &grip_of(target), Mode::Tiny, false);
    }
    let properties = object
        .preview_field("properties")
        .and_then(Value::as_object);
    for (at, (name, value)) in properties
        .into_iter()
        .flatten()
        .take(items_limit(mode))
        .enumerate()
    {
        if at > 0 || object.preview_field("target").is_some() {
            rep.plain(", ");
        }
        rep.push(name, Some(Token::Property));
        rep.plain(": ");
        write_grip(rep, &grip_of(value), Mode::Tiny, false);
    }
    rep.plain(" }");
}

fn write_plain_object(rep: &mut Rep, object: &ObjectGrip, mode: Mode, top: bool) {
    let class = object.class.as_str();
    if mode == Mode::Tiny || object.preview.is_none() {
        rep.push(class, Some(Token::Type));
        if mode != Mode::Tiny && object.preview.is_none() {
            rep.plain(" { ");
            rep.push("…", Some(Token::Comment));
            rep.plain(" }");
        }
        return;
    }
    if class != "Object" || top {
        rep.push(class, Some(Token::Type));
        rep.plain(" ");
    }
    rep.plain("{ ");
    let properties = object
        .preview_field("ownProperties")
        .and_then(Value::as_object);
    let total = object
        .preview_field("ownPropertiesLength")
        .and_then(Value::as_u64)
        .unwrap_or_default() as usize;
    let limit = items_limit(mode);
    let mut shown = 0;
    for (name, descriptor) in properties.into_iter().flatten().take(limit) {
        if shown > 0 {
            rep.plain(", ");
        }
        rep.push(name, Some(Token::Property));
        rep.plain(": ");
        match descriptor.get("value") {
            Some(value) => write_grip(rep, &grip_of(value), Mode::Tiny, false),
            None => rep.push("Getter", Some(Token::Comment)),
        }
        shown += 1;
    }
    if total > shown {
        if shown > 0 {
            rep.plain(", ");
        }
        rep.push("…", Some(Token::Comment));
    }
    rep.plain(" }");
}

pub(crate) fn format_with_substitutions(arguments: &[Grip]) -> (Rep, usize) {
    let mut rep = Rep::default();
    let Some(Grip::String(format)) = arguments.first() else {
        return (rep, 0);
    };
    let format = format.initial();
    let mut used = 1;
    let mut chars = format.char_indices().peekable();
    let mut plain = String::new();
    while let Some((_, character)) = chars.next() {
        if character != '%' {
            plain.push(character);
            continue;
        }
        let Some(&(_, directive)) = chars.peek() else {
            plain.push('%');
            break;
        };
        match directive {
            '%' => {
                chars.next();
                plain.push('%');
            }
            's' | 'd' | 'i' | 'f' | 'o' | 'O' | 'c' => {
                chars.next();
                rep.plain(&plain);
                plain.clear();
                if directive == 'c' {
                    used += 1;
                    continue;
                }
                match arguments.get(used) {
                    Some(argument) => {
                        match (directive, argument) {
                            ('d' | 'i', Grip::Number(value)) => {
                                rep.push(&format!("{}", value.trunc() as i64), Some(Token::Number));
                            }
                            ('s', Grip::String(text)) => rep.plain(text.initial()),
                            (_, argument) => write_grip(&mut rep, argument, Mode::Short, false),
                        }
                        used += 1;
                    }
                    None => {
                        let _ = write!(plain, "%{directive}");
                    }
                }
            }
            _ => plain.push('%'),
        }
    }
    rep.plain(&plain);
    (rep, used)
}

pub(crate) fn concat(mut first: Rep, second: Rep) -> Rep {
    let start = first.text.len();
    first.text.push_str(&second.text);
    first.spans.extend(
        second
            .spans
            .into_iter()
            .map(|(range, token)| (range.start + start..range.end + start, token)),
    );
    first
}

pub(crate) fn join_arguments(arguments: &[Grip]) -> Rep {
    let (mut rep, used) = match arguments.first() {
        Some(Grip::String(format)) if format.initial().contains('%') => {
            format_with_substitutions(arguments)
        }
        _ => (Rep::default(), 0),
    };
    for (at, argument) in arguments.iter().enumerate().skip(used) {
        if at > 0 || used > 0 {
            rep.plain(" ");
        }
        let part = render_argument(argument);
        let start = rep.text.len();
        rep.text.push_str(&part.text);
        rep.spans.extend(
            part.spans
                .into_iter()
                .map(|(range, token)| (range.start + start..range.end + start, token)),
        );
    }
    rep
}
