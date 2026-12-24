use std::borrow::Cow;
use std::fmt::Write;

use rikka_model_core::glam::{Quat, Vec2, Vec3, Vec4};

use crate::asset::Guid;

const HEADER: &str = "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n";
const NATIVE: i64 = 2;
const IMPORTED: i64 = 3;

/// A value of an asset Unity keeps as text.
#[derive(Clone, Debug, PartialEq)]
pub enum UnityYaml {
    Text(String),
    Integer(i64),
    Number(f32),
    /// Fields on lines of their own.
    Fields(Vec<(Cow<'static, str>, UnityYaml)>),
    /// Fields on one line, as Unity writes vectors and references.
    Inline(Vec<(&'static str, UnityYaml)>),
    Items(Vec<UnityYaml>),
}

impl UnityYaml {
    pub fn fields<K: Into<Cow<'static, str>>>(
        fields: impl IntoIterator<Item = (K, UnityYaml)>,
    ) -> UnityYaml {
        UnityYaml::Fields(
            fields
                .into_iter()
                .map(|(name, value)| (name.into(), value))
                .collect(),
        )
    }

    pub fn items(items: impl IntoIterator<Item = UnityYaml>) -> UnityYaml {
        UnityYaml::Items(items.into_iter().collect())
    }

    /// Points at an object of the same file, or at nothing with an id of 0.
    #[must_use]
    pub fn object(id: i64) -> UnityYaml {
        UnityYaml::Inline(vec![("fileID", id.into())])
    }

    /// Points at an object Unity makes when it imports a file, such as a texture or a script.
    #[must_use]
    pub fn imported(id: i64, guid: Guid) -> UnityYaml {
        reference(id, guid, IMPORTED)
    }

    /// Points at an asset Unity reads as it is, such as a material.
    #[must_use]
    pub fn native(id: i64, guid: Guid) -> UnityYaml {
        reference(id, guid, NATIVE)
    }

    /// Points at an asset that comes with Unity.
    #[must_use]
    pub fn built_in(id: i64, guid: Guid) -> UnityYaml {
        reference(id, guid, 0)
    }

    /// A list of numbers, which Unity writes as their bytes.
    #[must_use]
    pub fn packed(numbers: &[i32]) -> UnityYaml {
        let mut text = String::with_capacity(numbers.len() * 8);
        for byte in numbers.iter().flat_map(|number| number.to_le_bytes()) {
            write!(text, "{byte:02x}").expect("text grows");
        }
        UnityYaml::Text(text)
    }

    fn write(&self, out: &mut String, indent: usize) {
        match self {
            Self::Fields(fields) if !fields.is_empty() => {
                out.push('\n');
                write_fields(out, fields, indent, indent);
            }
            Self::Items(items) if !items.is_empty() => {
                out.push('\n');
                for item in items {
                    let _ = write!(out, "{:indent$}- ", "");
                    match item {
                        Self::Fields(fields) if !fields.is_empty() => {
                            write_fields(out, fields, 0, indent + 2);
                        }
                        item => item.write_line(out),
                    }
                }
            }
            value => {
                out.push(' ');
                value.write_line(out);
            }
        }
    }

    fn write_line(&self, out: &mut String) {
        self.write_flow(out);
        out.push('\n');
    }

    fn write_flow(&self, out: &mut String) {
        match self {
            Self::Text(text) => write_text(out, text),
            Self::Integer(value) => {
                let _ = write!(out, "{value}");
            }
            Self::Number(value) => {
                let value = if value.is_finite() { *value + 0.0 } else { 0.0 };
                let _ = write!(out, "{value}");
            }
            Self::Fields(fields) => {
                write_flow_fields(out, fields.iter().map(|(name, value)| (&**name, value)));
            }
            Self::Items(items) => {
                out.push('[');
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        out.push_str(", ");
                    }
                    item.write_flow(out);
                }
                out.push(']');
            }
            Self::Inline(fields) => {
                write_flow_fields(out, fields.iter().map(|(name, value)| (*name, value)));
            }
        }
    }
}

/// Writes the value on one line.
impl std::fmt::Display for UnityYaml {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut line = String::new();
        self.write_flow(&mut line);
        f.write_str(&line)
    }
}

fn write_flow_fields<'v>(out: &mut String, fields: impl Iterator<Item = (&'v str, &'v UnityYaml)>) {
    out.push('{');
    for (index, (name, value)) in fields.enumerate() {
        if index > 0 {
            out.push_str(", ");
        }
        let _ = write!(out, "{name}: ");
        value.write_flow(out);
    }
    out.push('}');
}

fn reference(id: i64, guid: Guid, kind: i64) -> UnityYaml {
    UnityYaml::Inline(vec![
        ("fileID", id.into()),
        ("guid", UnityYaml::Text(guid.to_string())),
        ("type", kind.into()),
    ])
}

fn write_fields(
    out: &mut String,
    fields: &[(Cow<'static, str>, UnityYaml)],
    first: usize,
    indent: usize,
) {
    for (index, (name, value)) in fields.iter().enumerate() {
        let before = if index == 0 { first } else { indent };
        let _ = write!(out, "{:before$}{name}:", "");
        let nested = match value {
            UnityYaml::Fields(_) => indent + 2,
            _ => indent,
        };
        value.write(out, nested);
    }
}

fn is_plain(text: &str) -> bool {
    let first_is_plain = text
        .chars()
        .next()
        .is_some_and(|first| first.is_ascii_alphanumeric() || matches!(first, '_' | '/' | '$'));
    first_is_plain
        && !text.ends_with([' ', ':'])
        && !text.contains(": ")
        && !text.contains(" #")
        && text.chars().all(|found| {
            matches!(found, ' '..='~') && !matches!(found, ',' | '{' | '}' | '[' | ']' | '"' | '\\')
        })
        && !matches!(
            text,
            "null" | "true" | "false" | "yes" | "no" | "on" | "off" | "y" | "n"
        )
}

fn write_text(out: &mut String, text: &str) {
    if text.is_empty() || is_plain(text) {
        out.push_str(text);
        return;
    }
    out.push('"');
    for found in text.chars() {
        let _ = match found {
            '"' | '\\' => write!(out, "\\{found}"),
            '\n' => write!(out, "\\n"),
            '\r' => write!(out, "\\r"),
            '\t' => write!(out, "\\t"),
            ' '..='~' => write!(out, "{found}"),
            _ => match u32::from(found) {
                code @ 0..=0xff => write!(out, "\\x{code:02X}"),
                code @ 0x100..=0xffff => write!(out, "\\u{code:04X}"),
                code => write!(out, "\\U{code:08X}"),
            },
        };
    }
    out.push('"');
}

impl From<i64> for UnityYaml {
    fn from(value: i64) -> UnityYaml {
        UnityYaml::Integer(value)
    }
}

impl From<i32> for UnityYaml {
    fn from(value: i32) -> UnityYaml {
        UnityYaml::Integer(value.into())
    }
}

impl From<bool> for UnityYaml {
    fn from(value: bool) -> UnityYaml {
        UnityYaml::Integer(value.into())
    }
}

impl From<f32> for UnityYaml {
    fn from(value: f32) -> UnityYaml {
        UnityYaml::Number(value)
    }
}

impl From<&str> for UnityYaml {
    fn from(value: &str) -> UnityYaml {
        UnityYaml::Text(value.to_owned())
    }
}

impl From<String> for UnityYaml {
    fn from(value: String) -> UnityYaml {
        UnityYaml::Text(value)
    }
}

impl From<Vec2> for UnityYaml {
    fn from(value: Vec2) -> UnityYaml {
        UnityYaml::Inline(vec![("x", value.x.into()), ("y", value.y.into())])
    }
}

impl From<Vec3> for UnityYaml {
    fn from(value: Vec3) -> UnityYaml {
        UnityYaml::Inline(vec![
            ("x", value.x.into()),
            ("y", value.y.into()),
            ("z", value.z.into()),
        ])
    }
}

impl From<Quat> for UnityYaml {
    fn from(value: Quat) -> UnityYaml {
        UnityYaml::Inline(vec![
            ("x", value.x.into()),
            ("y", value.y.into()),
            ("z", value.z.into()),
            ("w", value.w.into()),
        ])
    }
}

impl From<Vec4> for UnityYaml {
    fn from(value: Vec4) -> UnityYaml {
        UnityYaml::Inline(vec![
            ("r", value.x.into()),
            ("g", value.y.into()),
            ("b", value.z.into()),
            ("a", value.w.into()),
        ])
    }
}

/// An object of a prefab or another asset Unity keeps as text.
#[derive(Clone, Debug, PartialEq)]
pub struct UnityObject {
    class: u32,
    kind: &'static str,
    id: i64,
    is_stripped: bool,
    fields: Vec<(Cow<'static, str>, UnityYaml)>,
}

impl UnityObject {
    #[must_use]
    pub fn new(class: u32, kind: &'static str, id: i64) -> UnityObject {
        UnityObject {
            class,
            kind,
            id,
            is_stripped: false,
            fields: Vec::new(),
        }
    }

    /// Stands for an object of another file this file points into.
    #[must_use]
    pub fn stripped(mut self) -> UnityObject {
        self.is_stripped = true;
        self
    }

    #[must_use]
    pub fn field(
        mut self,
        name: impl Into<Cow<'static, str>>,
        value: impl Into<UnityYaml>,
    ) -> UnityObject {
        self.set(name, value);
        self
    }

    pub fn set(&mut self, name: impl Into<Cow<'static, str>>, value: impl Into<UnityYaml>) {
        self.fields.push((name.into(), value.into()));
    }

    #[must_use]
    pub fn id(&self) -> i64 {
        self.id
    }
}

/// Writes objects the way Unity keeps them in one file.
#[must_use]
pub fn unity_yaml<'a>(objects: impl IntoIterator<Item = &'a UnityObject>) -> String {
    let mut out = HEADER.to_owned();
    for object in objects {
        let ending = if object.is_stripped { " stripped" } else { "" };
        let _ = writeln!(out, "--- !u!{} &{}{ending}", object.class, object.id);
        let _ = writeln!(out, "{}:", object.kind);
        write_fields(&mut out, &object.fields, 2, 2);
    }
    out
}
