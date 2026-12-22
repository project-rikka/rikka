use std::fmt::Debug;

use rikka_assist_steps::{Fields, Parsed, absolute};
use serde_json::Value as Json;

use crate::order::{ClipRef, MediaRef, Source, Targets};
use crate::time::{Length, Span, Time};
use crate::vocabulary::Names;

const LAYERS: u64 = 1000;

/// What an editing call's fields hold beyond plain values.
pub(crate) trait EditorFields {
    fn time(&mut self, name: &str) -> Parsed<Option<Time>>;
    fn length(&mut self, name: &str) -> Parsed<Option<Length>>;
    fn needed_length(&mut self, name: &str) -> Parsed<Length>;
    fn span(&mut self) -> Parsed<Option<Span>>;
    fn pick<T: Copy + PartialEq + Debug>(
        &mut self,
        name: &str,
        names: &Names<T>,
    ) -> Parsed<Option<T>>;
    fn needed_pick<T: Copy + PartialEq + Debug>(
        &mut self,
        name: &str,
        names: &Names<T>,
    ) -> Parsed<T>;
    fn clip(&mut self, name: &str) -> Parsed<Option<ClipRef>>;
    fn needed_clip(&mut self, name: &str) -> Parsed<ClipRef>;
    fn clips(&mut self, name: &str) -> Parsed<Option<Vec<ClipRef>>>;
    fn needed_clips(&mut self) -> Parsed<Vec<ClipRef>>;
    fn targets(&mut self) -> Parsed<Targets>;
    fn media(&mut self, name: &str) -> Parsed<MediaRef>;
    fn source(&mut self) -> Parsed<Source>;
    fn layer(&mut self, name: &str) -> Parsed<Option<usize>>;
}

impl EditorFields for Fields {
    fn time(&mut self, name: &str) -> Parsed<Option<Time>> {
        self.read(name, Time::parse)
    }

    fn length(&mut self, name: &str) -> Parsed<Option<Length>> {
        self.read(name, Length::parse)
    }

    fn needed_length(&mut self, name: &str) -> Parsed<Length> {
        self.needed_read(name, Length::parse)
    }

    fn span(&mut self) -> Parsed<Option<Span>> {
        match (self.time("from")?, self.time("to")?) {
            (None, None) => Ok(None),
            (from, to) => Ok(Some(Span {
                from: from.unwrap_or(Time::Start),
                to: to.unwrap_or(Time::End),
            })),
        }
    }

    fn pick<T: Copy + PartialEq + Debug>(
        &mut self,
        name: &str,
        names: &Names<T>,
    ) -> Parsed<Option<T>> {
        self.read(name, |value| names.find(value.as_str().unwrap_or_default()))
    }

    fn needed_pick<T: Copy + PartialEq + Debug>(
        &mut self,
        name: &str,
        names: &Names<T>,
    ) -> Parsed<T> {
        self.pick(name, names)?
            .ok_or_else(|| format!("{} needs `{name}`: {}", self.what(), names.listed()))
    }

    fn clip(&mut self, name: &str) -> Parsed<Option<ClipRef>> {
        self.read(name, clip)
    }

    fn needed_clip(&mut self, name: &str) -> Parsed<ClipRef> {
        self.needed_read(name, clip)
    }

    fn clips(&mut self, name: &str) -> Parsed<Option<Vec<ClipRef>>> {
        self.read(name, |value| match value {
            Json::Array(values) if !values.is_empty() => values.iter().map(clip).collect(),
            Json::Array(_) => Err("the list is empty".to_owned()),
            one => clip(one).map(|clip| vec![clip]),
        })
    }

    fn needed_clips(&mut self) -> Parsed<Vec<ClipRef>> {
        self.clips("clips")?
            .ok_or_else(|| format!("{} needs `clips`", self.what()))
    }

    fn targets(&mut self) -> Parsed<Targets> {
        Ok(Targets {
            clips: self.needed_clips()?,
            alone: self.flag("alone")?.unwrap_or(false),
        })
    }

    fn media(&mut self, name: &str) -> Parsed<MediaRef> {
        self.needed_read(name, media)
    }

    fn source(&mut self) -> Parsed<Source> {
        Ok(self
            .read("source", |value| match value.as_str() {
                Some("program") => Ok(Source::Program),
                _ => media(value).map(Source::Media),
            })?
            .unwrap_or(Source::Program))
    }

    fn layer(&mut self, name: &str) -> Parsed<Option<usize>> {
        self.read(name, |value| match value.as_u64() {
            Some(layer) if layer < LAYERS => Ok(layer as usize),
            _ => Err(format!("{value} is no layer from 0 to {}", LAYERS - 1)),
        })
    }
}

fn clip(value: &Json) -> Parsed<ClipRef> {
    match (value.as_u64(), value.as_str()) {
        (Some(id), _) if id > 0 => Ok(ClipRef::Id(id)),
        (_, Some(text)) => ClipRef::read(text),
        _ => Err(format!(
            "{value} is no clip; give an id such as \"c12\", or the `as` of an earlier step"
        )),
    }
}

fn media(value: &Json) -> Parsed<MediaRef> {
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
