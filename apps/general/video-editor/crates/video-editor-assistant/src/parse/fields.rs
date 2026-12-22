use std::path::PathBuf;

use rikka_prompt::listed;
use rikka_types::{Color, Point};
use serde_json::{Map, Value as Json};

use crate::order::{ClipRef, MediaRef, Source, Targets};
use crate::time::{Length, Parsed, Span, Time};
use crate::vocabulary::Names;

pub(crate) struct Fields {
    map: Map<String, Json>,
    known: &'static [&'static str],
    what: String,
}

impl Fields {
    pub(crate) fn of(value: Json, known: &'static [&'static str], what: &str) -> Parsed<Fields> {
        match value {
            Json::Object(map) => Ok(Fields {
                map,
                known,
                what: what.to_owned(),
            }),
            other => Err(format!("{what} takes an object, not {other}")),
        }
    }

    pub(crate) fn finish(self) -> Parsed<()> {
        match self.map.keys().next() {
            None => Ok(()),
            Some(name) => Err(format!(
                "`{name}` is no field of {}; its fields are {}",
                self.what,
                listed(self.known.iter().copied())
            )),
        }
    }

    fn take(&mut self, name: &str) -> Option<Json> {
        self.map.remove(name).filter(|value| !value.is_null())
    }

    fn needed(&mut self, name: &str) -> Parsed<Json> {
        self.take(name)
            .ok_or_else(|| format!("{} needs `{name}`", self.what))
    }

    fn named<T>(&self, name: &str, parsed: Parsed<T>) -> Parsed<T> {
        parsed.map_err(|reason| format!("`{name}`: {reason}"))
    }

    pub(crate) fn text(&mut self, name: &str) -> Parsed<Option<String>> {
        match self.take(name) {
            None => Ok(None),
            Some(Json::String(text)) => Ok(Some(text)),
            Some(other) => Err(format!("`{name}` takes text, not {other}")),
        }
    }

    pub(crate) fn needed_text(&mut self, name: &str) -> Parsed<String> {
        self.text(name)?
            .ok_or_else(|| format!("{} needs `{name}`", self.what))
    }

    pub(crate) fn number(&mut self, name: &str) -> Parsed<Option<f32>> {
        match self.take(name) {
            None => Ok(None),
            Some(Json::Number(number)) => number
                .as_f64()
                .filter(|value| value.is_finite())
                .map(|value| Some(value as f32))
                .ok_or_else(|| format!("`{name}` is no finite number")),
            Some(other) => Err(format!("`{name}` takes a number, not {other}")),
        }
    }

    pub(crate) fn needed_number(&mut self, name: &str) -> Parsed<f32> {
        self.number(name)?
            .ok_or_else(|| format!("{} needs `{name}`", self.what))
    }

    pub(crate) fn whole(&mut self, name: &str) -> Parsed<Option<u64>> {
        match self.take(name) {
            None => Ok(None),
            Some(Json::Number(number)) => number
                .as_u64()
                .map(Some)
                .ok_or_else(|| format!("`{name}` takes a whole number, not {number}")),
            Some(other) => Err(format!("`{name}` takes a whole number, not {other}")),
        }
    }

    pub(crate) fn integer(&mut self, name: &str) -> Parsed<Option<i64>> {
        match self.take(name) {
            None => Ok(None),
            Some(Json::Number(number)) => number
                .as_i64()
                .map(Some)
                .ok_or_else(|| format!("`{name}` takes a whole number, not {number}")),
            Some(other) => Err(format!("`{name}` takes a whole number, not {other}")),
        }
    }

    pub(crate) fn flag(&mut self, name: &str) -> Parsed<Option<bool>> {
        match self.take(name) {
            None => Ok(None),
            Some(Json::Bool(flag)) => Ok(Some(flag)),
            Some(other) => Err(format!("`{name}` takes true or false, not {other}")),
        }
    }

    pub(crate) fn time(&mut self, name: &str) -> Parsed<Option<Time>> {
        match self.take(name) {
            None => Ok(None),
            Some(value) => self.named(name, Time::parse(&value)).map(Some),
        }
    }

    pub(crate) fn needed_time(&mut self, name: &str) -> Parsed<Time> {
        let value = self.needed(name)?;
        self.named(name, Time::parse(&value))
    }

    pub(crate) fn length(&mut self, name: &str) -> Parsed<Option<Length>> {
        match self.take(name) {
            None => Ok(None),
            Some(value) => self.named(name, Length::parse(&value)).map(Some),
        }
    }

    pub(crate) fn needed_length(&mut self, name: &str) -> Parsed<Length> {
        let value = self.needed(name)?;
        self.named(name, Length::parse(&value))
    }

    pub(crate) fn span(&mut self) -> Parsed<Option<Span>> {
        match (self.time("from")?, self.time("to")?) {
            (None, None) => Ok(None),
            (from, to) => Ok(Some(Span {
                from: from.unwrap_or(Time::Start),
                to: to.unwrap_or(Time::End),
            })),
        }
    }

    pub(crate) fn point(&mut self, name: &str) -> Parsed<Option<Point>> {
        match self.take(name) {
            None => Ok(None),
            Some(value) => self.named(name, point(&value)).map(Some),
        }
    }

    pub(crate) fn color(&mut self, name: &str) -> Parsed<Option<Color>> {
        match self.take(name) {
            None => Ok(None),
            Some(value) => self.named(name, color(&value)).map(Some),
        }
    }

    pub(crate) fn optional_color(&mut self, name: &str) -> Parsed<Option<Option<Color>>> {
        match self.map.remove(name) {
            None => Ok(None),
            Some(Json::Null) => Ok(Some(None)),
            Some(Json::String(none)) if none == "none" => Ok(Some(None)),
            Some(value) => self
                .named(name, color(&value))
                .map(|color| Some(Some(color))),
        }
    }

    pub(crate) fn choice<T: Copy + PartialEq + std::fmt::Debug>(
        &mut self,
        name: &str,
        names: &Names<T>,
    ) -> Parsed<Option<T>> {
        match self.text(name)? {
            None => Ok(None),
            Some(text) => self.named(name, names.find(&text)).map(Some),
        }
    }

    pub(crate) fn needed_choice<T: Copy + PartialEq + std::fmt::Debug>(
        &mut self,
        name: &str,
        names: &Names<T>,
    ) -> Parsed<T> {
        self.choice(name, names)?
            .ok_or_else(|| format!("{} needs `{name}`: {}", self.what, names.listed()))
    }

    pub(crate) fn clip(&mut self, name: &str) -> Parsed<Option<ClipRef>> {
        match self.take(name) {
            None => Ok(None),
            Some(value) => self.named(name, clip(&value)).map(Some),
        }
    }

    pub(crate) fn needed_clip(&mut self, name: &str) -> Parsed<ClipRef> {
        let value = self.needed(name)?;
        self.named(name, clip(&value))
    }

    pub(crate) fn clips(&mut self, name: &str) -> Parsed<Option<Vec<ClipRef>>> {
        match self.take(name) {
            None => Ok(None),
            Some(Json::Array(values)) if !values.is_empty() => self
                .named(name, values.iter().map(clip).collect::<Parsed<Vec<_>>>())
                .map(Some),
            Some(value @ (Json::Number(_) | Json::String(_))) => {
                self.named(name, clip(&value)).map(|one| Some(vec![one]))
            }
            Some(other) => Err(format!(
                "`{name}` takes clip ids such as [\"c12\"], not {other}"
            )),
        }
    }

    pub(crate) fn needed_clips(&mut self, name: &str) -> Parsed<Vec<ClipRef>> {
        self.clips(name)?
            .ok_or_else(|| format!("{} needs `{name}`", self.what))
    }

    pub(crate) fn targets(&mut self) -> Parsed<Targets> {
        Ok(Targets {
            clips: self.needed_clips("clips")?,
            alone: self.flag("alone")?.unwrap_or(false),
        })
    }

    pub(crate) fn media(&mut self, name: &str) -> Parsed<MediaRef> {
        let value = self.needed(name)?;
        self.named(name, media(&value))
    }

    pub(crate) fn source(&mut self) -> Parsed<Source> {
        match self.take("source") {
            None => Ok(Source::Program),
            Some(Json::String(program)) if program == "program" => Ok(Source::Program),
            Some(value) => self.named("source", media(&value)).map(Source::Media),
        }
    }

    pub(crate) fn path(&mut self, name: &str) -> Parsed<Option<PathBuf>> {
        match self.text(name)? {
            None => Ok(None),
            Some(text) => self.named(name, absolute(&text)).map(Some),
        }
    }

    pub(crate) fn needed_path(&mut self, name: &str) -> Parsed<PathBuf> {
        self.path(name)?
            .ok_or_else(|| format!("{} needs `{name}`", self.what))
    }

    pub(crate) fn layer(&mut self, name: &str) -> Parsed<Option<usize>> {
        match self.whole(name)? {
            None => Ok(None),
            Some(layer) if layer < LAYERS => Ok(Some(layer as usize)),
            Some(layer) => Err(format!(
                "layer {layer} is beyond the last layer {}",
                LAYERS - 1
            )),
        }
    }

    pub(crate) fn array(&mut self, name: &str) -> Parsed<Option<Vec<Json>>> {
        match self.take(name) {
            None => Ok(None),
            Some(Json::Array(values)) => Ok(Some(values)),
            Some(other) => Err(format!("`{name}` takes a list, not {other}")),
        }
    }

    pub(crate) fn object(&mut self, name: &str) -> Parsed<Option<Map<String, Json>>> {
        match self.take(name) {
            None => Ok(None),
            Some(Json::Object(map)) => Ok(Some(map)),
            Some(other) => Err(format!("`{name}` takes an object, not {other}")),
        }
    }

    pub(crate) fn has(&self, name: &str) -> bool {
        self.map.contains_key(name)
    }

    pub(crate) fn take_raw(&mut self, name: &str) -> Option<Json> {
        self.map.remove(name)
    }
}

const LAYERS: u64 = 1000;

pub(crate) fn clip(value: &Json) -> Parsed<ClipRef> {
    let id = match value {
        Json::Number(number) => number.as_u64(),
        Json::String(text) => text.strip_prefix('c').unwrap_or(text).parse::<u64>().ok(),
        _ => None,
    };
    id.filter(|id| *id > 0)
        .map(ClipRef)
        .ok_or_else(|| format!("{value} is no clip id; clip ids look like \"c12\""))
}

pub(crate) fn media(value: &Json) -> Parsed<MediaRef> {
    match value {
        Json::String(text) => match text.strip_prefix('m').and_then(|id| id.parse::<u64>().ok()) {
            Some(id) => Ok(MediaRef::Id(id)),
            None => absolute(text).map(MediaRef::Path),
        },
        other => Err(format!(
            "{other} is no media; give an absolute path or a media id such as \"m3\""
        )),
    }
}

pub(crate) fn absolute(text: &str) -> Parsed<PathBuf> {
    let path = PathBuf::from(text);
    match path.is_absolute() {
        true => Ok(path),
        false => Err(format!("\"{text}\" is no absolute path")),
    }
}

pub(crate) fn point(value: &Json) -> Parsed<Point> {
    match value.as_array().map(Vec::as_slice) {
        Some([x, y]) => match (x.as_f64(), y.as_f64()) {
            (Some(x), Some(y)) if x.is_finite() && y.is_finite() => {
                Ok(Point::new(x as f32, y as f32))
            }
            _ => Err(format!("{value} is no [x, y] point")),
        },
        _ => Err(format!("{value} is no [x, y] point")),
    }
}

pub(crate) fn color(value: &Json) -> Parsed<Color> {
    let text = value.as_str().unwrap_or_default();
    let digits = text.strip_prefix('#').map_or(0, str::len);
    match digits {
        6 | 8 => Color::parse_hex(text),
        _ => None,
    }
    .ok_or_else(|| format!("{value} is no color; give #rrggbb or #rrggbbaa"))
}
