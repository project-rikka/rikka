use std::ops::RangeInclusive;
use std::path::PathBuf;

use rikka_prompt::{listed, number};
use rikka_types::{Color, Point};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::near::unknown;
use crate::{Op, Parsed};

const OP: &str = "op";

/// The fields one object of a call was given. Each reader takes its field out;
/// a field that is left over or unknown is refused, and `null` counts as absent.
#[derive(Debug)]
pub struct Fields {
    what: String,
    values: Map<String, Value>,
    known: Vec<&'static str>,
}

impl Fields {
    pub(crate) fn of_step(value: Value, ops: &'static [Op]) -> Parsed<Fields> {
        let Value::Object(mut values) = value else {
            return Err(format!("a step is an object that names its `{OP}`"));
        };
        let names = || ops.iter().map(Op::name);
        let named = match values.remove(OP) {
            Some(Value::String(named)) => named,
            _ => return Err(format!("a step names its `{OP}`: {}", listed(names()))),
        };
        let op = ops
            .iter()
            .find(|op| op.name() == named)
            .ok_or_else(|| unknown("op", &named, names()))?;
        let known = op.fields().map(crate::Field::name).collect();
        let fields = Fields::taken(values, known, op.name())?;
        match op
            .fields()
            .find(|field| field.is_needed() && !fields.has(field.name()))
        {
            Some(missing) => Err(format!("`{}` is missing", missing.name())),
            None => Ok(fields),
        }
    }

    pub fn of(value: Value, known: &[&'static str], what: &str) -> Parsed<Fields> {
        match value {
            Value::Object(values) => Fields::taken(values, known.to_vec(), what),
            other => Err(format!("{what} takes an object, not {other}")),
        }
    }

    fn taken(
        mut values: Map<String, Value>,
        known: Vec<&'static str>,
        what: &str,
    ) -> Parsed<Fields> {
        values.retain(|_, value| !value.is_null());
        if let Some(stray) = values.keys().find(|name| !known.contains(&name.as_str())) {
            return Err(match known.is_empty() {
                true => format!("`{stray}` is no field here; {what} takes none"),
                false => format!(
                    "`{stray}` is no field here; {what} takes {}",
                    listed(known.iter().copied())
                ),
            });
        }
        Ok(Fields {
            what: what.to_owned(),
            values,
            known,
        })
    }

    #[must_use]
    pub fn what(&self) -> &str {
        &self.what
    }

    #[must_use]
    pub fn has(&self, name: &str) -> bool {
        self.values.contains_key(name)
    }

    pub fn finish(self) -> Parsed<()> {
        match self.values.keys().next() {
            None => Ok(()),
            Some(name) => Err(format!(
                "`{name}` does not go with the other fields; {} takes {}",
                self.what,
                listed(self.known.iter().copied())
            )),
        }
    }

    /// Takes every field that is left, for a reader of whole objects.
    pub fn rest(&mut self) -> Map<String, Value> {
        std::mem::take(&mut self.values)
    }

    pub fn value(&mut self, name: &str) -> Option<Value> {
        self.values.remove(name)
    }

    pub fn needed_value(&mut self, name: &str) -> Parsed<Value> {
        self.value(name)
            .ok_or_else(|| format!("{} needs `{name}`", self.what))
    }

    /// Reads a field through `read`, naming the field when it refuses.
    pub fn read<T>(
        &mut self,
        name: &str,
        read: impl FnOnce(&Value) -> Parsed<T>,
    ) -> Parsed<Option<T>> {
        self.value(name)
            .map(|value| read(&value).map_err(|reason| format!("`{name}`: {reason}")))
            .transpose()
    }

    pub fn needed_read<T>(
        &mut self,
        name: &str,
        read: impl FnOnce(&Value) -> Parsed<T>,
    ) -> Parsed<T> {
        self.read(name, read)?
            .ok_or_else(|| format!("{} needs `{name}`", self.what))
    }

    pub fn take<T: DeserializeOwned>(&mut self, name: &str) -> Parsed<Option<T>> {
        self.read(name, |value| {
            T::deserialize(value).map_err(|error| format!("{value} does not fit: {error}"))
        })
    }

    pub fn need<T: DeserializeOwned>(&mut self, name: &str) -> Parsed<T> {
        self.take(name)?
            .ok_or_else(|| format!("{} needs `{name}`", self.what))
    }

    pub fn text(&mut self, name: &str) -> Parsed<Option<String>> {
        self.take(name)
    }

    pub fn needed_text(&mut self, name: &str) -> Parsed<String> {
        self.need(name)
    }

    /// A trimmed name that is not empty.
    pub fn name(&mut self, name: &str) -> Parsed<Option<String>> {
        self.read(name, |value| match value.as_str().map(str::trim) {
            Some(text) if !text.is_empty() => Ok(text.to_owned()),
            _ => Err(format!("{value} is no name")),
        })
    }

    pub fn flag(&mut self, name: &str) -> Parsed<Option<bool>> {
        self.read(name, |value| {
            value
                .as_bool()
                .ok_or_else(|| format!("takes true or false, not {value}"))
        })
    }

    pub fn number(&mut self, name: &str) -> Parsed<Option<f32>> {
        self.read(name, finite)
    }

    pub fn needed_number(&mut self, name: &str) -> Parsed<f32> {
        self.needed_read(name, finite)
    }

    pub fn number_in(
        &mut self,
        name: &str,
        range: RangeInclusive<f32>,
        unit: &str,
    ) -> Parsed<Option<f32>> {
        self.read(name, |value| {
            let value = finite(value)?;
            match range.contains(&value) {
                true => Ok(value),
                false => Err(format!(
                    "{} is outside {} to {}{unit}",
                    number(f64::from(value)),
                    number(f64::from(*range.start())),
                    number(f64::from(*range.end()))
                )),
            }
        })
    }

    /// A percentage, answered as a share of one.
    pub fn percent(&mut self, name: &str) -> Parsed<Option<f32>> {
        Ok(self
            .number_in(name, 0.0..=100.0, " %")?
            .map(|percent| percent / 100.0))
    }

    pub fn whole(&mut self, name: &str) -> Parsed<Option<u64>> {
        self.read(name, |value| {
            value
                .as_u64()
                .ok_or_else(|| format!("takes a whole number from 0, not {value}"))
        })
    }

    /// A whole number that fits 32 bits, such as a frame or a side in pixels.
    pub fn count(&mut self, name: &str) -> Parsed<Option<u32>> {
        self.count_in(name, 0..=u32::MAX)
    }

    pub fn needed_count(&mut self, name: &str) -> Parsed<u32> {
        self.count(name)?
            .ok_or_else(|| format!("{} needs `{name}`", self.what))
    }

    pub fn count_in(&mut self, name: &str, range: RangeInclusive<u32>) -> Parsed<Option<u32>> {
        self.read(name, |value| {
            value
                .as_u64()
                .and_then(|count| u32::try_from(count).ok())
                .filter(|count| range.contains(count))
                .ok_or_else(|| match *range.end() {
                    u32::MAX => format!("takes a whole number from {}, not {value}", range.start()),
                    end => format!(
                        "takes a whole number from {} to {end}, not {value}",
                        range.start()
                    ),
                })
        })
    }

    pub fn integer(&mut self, name: &str) -> Parsed<Option<i64>> {
        self.read(name, |value| {
            value
                .as_i64()
                .ok_or_else(|| format!("takes a whole number, not {value}"))
        })
    }

    pub fn point(&mut self, name: &str) -> Parsed<Option<Point>> {
        self.read(name, point)
    }

    pub fn needed_point(&mut self, name: &str) -> Parsed<Point> {
        self.needed_read(name, point)
    }

    pub fn color(&mut self, name: &str) -> Parsed<Option<Color>> {
        self.read(name, color)
    }

    /// A color, or `"none"` for no color at all.
    pub fn optional_color(&mut self, name: &str) -> Parsed<Option<Option<Color>>> {
        self.read(name, |value| match value.as_str() {
            Some("none") => Ok(None),
            _ => color(value).map(Some),
        })
    }

    pub fn choice<T: Copy>(
        &mut self,
        name: &str,
        choices: &[(&'static str, T)],
    ) -> Parsed<Option<T>> {
        self.read(name, |value| {
            let asked = value.as_str().unwrap_or_default();
            choices
                .iter()
                .find(|(known, _)| *known == asked)
                .map(|(_, choice)| *choice)
                .ok_or_else(|| {
                    format!(
                        "{value} is no choice; use {}",
                        listed(choices.iter().map(|(known, _)| *known))
                    )
                })
        })
    }

    pub fn needed_choice<T: Copy>(
        &mut self,
        name: &str,
        choices: &[(&'static str, T)],
    ) -> Parsed<T> {
        self.choice(name, choices)?.ok_or_else(|| {
            format!(
                "{} needs `{name}`: {}",
                self.what,
                listed(choices.iter().map(|(known, _)| *known))
            )
        })
    }

    pub fn array(&mut self, name: &str) -> Parsed<Option<Vec<Value>>> {
        self.read(name, |value| {
            value
                .as_array()
                .cloned()
                .ok_or_else(|| format!("takes a list, not {value}"))
        })
    }

    pub fn object(&mut self, name: &str) -> Parsed<Option<Map<String, Value>>> {
        self.read(name, |value| {
            value
                .as_object()
                .cloned()
                .ok_or_else(|| format!("takes an object, not {value}"))
        })
    }

    pub fn path(&mut self, name: &str) -> Parsed<Option<PathBuf>> {
        self.read(name, |value| match value.as_str() {
            Some(text) => absolute(text),
            None => Err(format!("takes an absolute path, not {value}")),
        })
    }

    pub fn needed_path(&mut self, name: &str) -> Parsed<PathBuf> {
        self.path(name)?
            .ok_or_else(|| format!("{} needs `{name}`", self.what))
    }
}

fn finite(value: &Value) -> Parsed<f32> {
    value
        .as_f64()
        .map(|value| value as f32)
        .filter(|value| value.is_finite())
        .ok_or_else(|| format!("takes a number, not {value}"))
}

pub fn absolute(text: &str) -> Parsed<PathBuf> {
    let path = PathBuf::from(text);
    match path.is_absolute() {
        true => Ok(path),
        false => Err(format!("\"{text}\" is no absolute path")),
    }
}

pub fn point(value: &Value) -> Parsed<Point> {
    match value.as_array().map(Vec::as_slice) {
        Some([x, y]) => match (finite(x), finite(y)) {
            (Ok(x), Ok(y)) => Ok(Point::new(x, y)),
            _ => Err(format!("{value} is no [x, y] point")),
        },
        _ => Err(format!("{value} is no [x, y] point")),
    }
}

pub fn triple(value: &Value) -> Parsed<[f32; 3]> {
    let refused = || format!("{value} is no [x, y, z]");
    match value.as_array().map(Vec::as_slice) {
        Some([x, y, z]) => match (finite(x), finite(y), finite(z)) {
            (Ok(x), Ok(y), Ok(z)) => Ok([x, y, z]),
            _ => Err(refused()),
        },
        _ => Err(refused()),
    }
}

pub fn color(value: &Value) -> Parsed<Color> {
    let text = value.as_str().unwrap_or_default();
    match text.strip_prefix('#').map(str::len) {
        Some(3 | 6 | 8) => Color::parse_hex(text),
        _ => None,
    }
    .ok_or_else(|| format!("{value} is no color; write \"#rrggbb\" or \"#rrggbbaa\""))
}
