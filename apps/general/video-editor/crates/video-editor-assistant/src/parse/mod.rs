mod fields;
mod steps;

use rikka_assist_steps::{Fields, Parsed, absolute, change_name};
use serde_json::Value as Json;
use video_editor_export::Target;

use crate::order::{
    EditOrder, ExportOrder, ExportRange, Frames, HistoryOrder, ListenOrder, NewOrder, OpenOrder,
    Order, ProjectOrder, ShotsOrder, ShowOrder, SubtitlesOrder, ViewAfter, ViewOrder,
};
use crate::steps::STEPS;
use crate::subtitles::SubtitleFormat;
use crate::time::Length;
use crate::vocabulary::{QUALITIES, TARGETS};
use fields::EditorFields;

pub const DEFAULT_TILE: u32 = 320;
pub const LARGEST_TILE: u32 = 1280;
pub const MOST_FRAMES: u32 = 48;
pub(crate) const CAPTIONS: &str = "captions";
const DEFAULT_SPREAD: u32 = 12;
const DEFAULT_SILENCE: f32 = -50.0;
const DEFAULT_SHORTEST: f64 = 0.4;
const MOST_CURVE: u32 = 400;
const MOST_HISTORY: u64 = 100;
const LISTED: u32 = 20;

fn tile(fields: &mut Fields) -> Parsed<u32> {
    match fields.whole("width")? {
        None => Ok(DEFAULT_TILE),
        Some(width) if (32..=u64::from(LARGEST_TILE)).contains(&width) => Ok(width as u32),
        Some(width) => Err(format!("`width` {width} lies outside 32–{LARGEST_TILE} px")),
    }
}

pub(crate) fn project(input: Json) -> Parsed<Order> {
    let mut fields = Fields::of(input, &["clip", "from", "to"], "Project")?;
    let order = ProjectOrder {
        clip: fields.clip("clip")?,
        span: fields.span()?,
    };
    fields.finish()?;
    Ok(Order::Project(order))
}

pub(crate) fn media(input: Json) -> Parsed<Order> {
    let mut fields = Fields::of(input, &["paths"], "Media")?;
    let paths = fields
        .array("paths")?
        .unwrap_or_default()
        .iter()
        .map(|path| match path {
            Json::String(text) => absolute(text),
            other => Err(format!("{other} is no absolute path")),
        })
        .collect::<Parsed<Vec<_>>>()?;
    fields.finish()?;
    Ok(Order::Media(paths))
}

pub(crate) fn shots(input: Json) -> Parsed<Order> {
    let mut fields = Fields::of(input, &["media", "sheet", "width"], "Shots")?;
    let order = ShotsOrder {
        media: fields.media("media")?,
        sheet: fields.flag("sheet")?.unwrap_or(true),
        width: match fields.has("width") {
            true => tile(&mut fields)?,
            false => DEFAULT_TILE / 2,
        },
    };
    fields.finish()?;
    Ok(Order::Shots(order))
}

pub(crate) fn listen(input: Json) -> Parsed<Order> {
    let mut fields = Fields::of(
        input,
        &[
            "source", "from", "to", "silence", "shortest", "beats", "curve",
        ],
        "Listen",
    )?;
    let order = ListenOrder {
        source: fields.source()?,
        span: fields.span()?,
        silence: fields.number("silence")?.unwrap_or(DEFAULT_SILENCE),
        shortest: fields
            .length("shortest")?
            .unwrap_or(Length::Seconds(DEFAULT_SHORTEST)),
        beats: fields.flag("beats")?.unwrap_or(false),
        curve: match fields.whole("curve")? {
            None => 0,
            Some(points) if points <= u64::from(MOST_CURVE) => points as u32,
            Some(points) => {
                return Err(format!("`curve` {points} is more than {MOST_CURVE} points"));
            }
        },
    };
    fields.finish()?;
    Ok(Order::Listen(order))
}

fn frames(fields: &mut Fields) -> Parsed<Frames> {
    let at = fields.array("at")?;
    let span = fields.span()?;
    let count = fields.whole("count")?;
    match (at, fields.flag("cuts")?.unwrap_or(false)) {
        (Some(_), true) => Err("give `at` or `cuts`, not both".to_owned()),
        (Some(times), false) if times.is_empty() || times.len() > MOST_FRAMES as usize => {
            Err(format!("`at` takes 1–{MOST_FRAMES} times"))
        }
        (Some(times), false) => times
            .iter()
            .map(crate::time::Time::parse)
            .collect::<Parsed<Vec<_>>>()
            .map(Frames::At),
        (None, true) => Ok(Frames::Cuts { span }),
        (None, false) => match count {
            None => Ok(Frames::Spread {
                span,
                count: DEFAULT_SPREAD,
            }),
            Some(count) if (1..=u64::from(MOST_FRAMES)).contains(&count) => Ok(Frames::Spread {
                span,
                count: count as u32,
            }),
            Some(count) => Err(format!("`count` {count} lies outside 1–{MOST_FRAMES}")),
        },
    }
}

pub(crate) fn view(input: Json) -> Parsed<Order> {
    let mut fields = Fields::of(
        input,
        &["source", "at", "from", "to", "count", "cuts", "width"],
        "View",
    )?;
    let source = fields.source()?;
    let frames = frames(&mut fields)?;
    let order = ViewOrder {
        source,
        frames,
        width: tile(&mut fields)?,
    };
    fields.finish()?;
    Ok(Order::View(order))
}

const EDIT_FIELDS: [&str; 3] = ["name", "steps", "view"];
const FRAMES: [&str; 6] = ["at", "from", "to", "count", "cuts", "width"];

pub(crate) fn edit(input: Json) -> Parsed<Order> {
    let mut fields = Fields::of(input, &EDIT_FIELDS, "Edit")?;
    let order = EditOrder {
        name: change_name(&fields.needed_text("name")?)?,
        steps: rikka_assist_steps::steps(fields.needed_value("steps")?, STEPS, steps::step)?,
        view: fields.read("view", view_after)?.flatten(),
    };
    fields.finish()?;
    Ok(Order::Edit(order))
}

fn view_after(value: &Json) -> Parsed<Option<ViewAfter>> {
    if let Some(shown) = value.as_bool() {
        return Ok(shown.then_some(ViewAfter {
            frames: None,
            width: DEFAULT_TILE,
        }));
    }
    let mut fields = Fields::of(value.clone(), &FRAMES, "view")?;
    let chooses = FRAMES[..5].iter().any(|name| fields.has(name));
    let shown = frames(&mut fields)?;
    let view = ViewAfter {
        frames: chooses.then_some(shown),
        width: tile(&mut fields)?,
    };
    fields.finish()?;
    Ok(Some(view))
}

pub(crate) fn show(input: Json) -> Parsed<Order> {
    let mut fields = Fields::of(input, &["at", "play", "select"], "Show")?;
    let order = ShowOrder {
        at: fields.time("at")?,
        play: fields.flag("play")?,
        select: fields.clips("select")?,
    };
    fields.finish()?;
    Ok(Order::Show(order))
}

pub(crate) fn fonts(input: Json) -> Parsed<Order> {
    let mut fields = Fields::of(input, &["search"], "Fonts")?;
    let search = fields.text("search")?;
    fields.finish()?;
    Ok(Order::Fonts(search))
}

pub(crate) fn history(input: Json) -> Parsed<Order> {
    let mut fields = Fields::of(input, &["action", "steps"], "History")?;
    let steps = match fields.whole("steps")? {
        None => None,
        Some(steps) if (1..=MOST_HISTORY).contains(&steps) => Some(steps as u32),
        Some(steps) => return Err(format!("`steps` {steps} lies outside 1–{MOST_HISTORY}")),
    };
    let order = match fields.needed_text("action")?.as_str() {
        "list" => HistoryOrder::List(steps.unwrap_or(LISTED)),
        "undo" => HistoryOrder::Undo(steps.unwrap_or(1)),
        "redo" => HistoryOrder::Redo(steps.unwrap_or(1)),
        other => {
            return Err(format!(
                "\"{other}\" is no action; use `list`, `undo` or `redo`"
            ));
        }
    };
    fields.finish()?;
    Ok(Order::History(order))
}

pub(crate) fn save(input: Json) -> Parsed<Order> {
    let mut fields = Fields::of(input, &["path"], "Save")?;
    let path = fields.path("path")?;
    fields.finish()?;
    if let Some(path) = &path
        && path.extension().and_then(|extension| extension.to_str())
            != Some(video_editor_project::EXTENSION)
    {
        return Err(format!(
            "projects are saved as .{}",
            video_editor_project::EXTENSION
        ));
    }
    Ok(Order::Save(path))
}

pub(crate) fn open(input: Json) -> Parsed<Order> {
    let mut fields = Fields::of(input, &["path", "discard"], "Open")?;
    let order = OpenOrder {
        path: fields.needed_path("path")?,
        discard: fields.flag("discard")?.unwrap_or(false),
    };
    fields.finish()?;
    Ok(Order::Open(order))
}

pub(crate) fn new(input: Json) -> Parsed<Order> {
    let mut fields = Fields::of(input, &["discard"], "New")?;
    let order = NewOrder {
        discard: fields.flag("discard")?.unwrap_or(false),
    };
    fields.finish()?;
    Ok(Order::New(order))
}

pub(crate) fn export(input: Json) -> Parsed<Order> {
    let mut fields = Fields::of(
        input,
        &[
            "target",
            "quality",
            "path",
            "range",
            "from",
            "to",
            "at",
            "short_side",
            "layer",
            "overwrite",
        ],
        "Export",
    )?;
    let target = fields.text("target")?;
    if target.as_deref() == Some(CAPTIONS) {
        return subtitles(fields);
    }
    let target = match target {
        Some(target) => TARGETS.find(&target)?,
        None => Target::Video,
    };
    let quality = fields.pick("quality", &QUALITIES)?;
    let path = fields.path("path")?;
    let named = fields.text("range")?;
    let span = fields.span()?;
    let range = match (named.as_deref(), span) {
        (Some(_), Some(_)) => return Err("give `range` or `from`/`to`, not both".to_owned()),
        (None, Some(span)) => ExportRange::Span(span),
        (None | Some("all"), None) => ExportRange::Whole,
        (Some("marks"), None) => ExportRange::Marks,
        (Some(other), None) => {
            return Err(format!("\"{other}\" is no range; use `all` or `marks`"));
        }
    };
    let order = ExportOrder {
        target,
        quality,
        path,
        range,
        at: fields.time("at")?,
        short_side: fields
            .whole("short_side")?
            .map(|side| {
                u32::try_from(side)
                    .ok()
                    .filter(|side| (16..=8192).contains(side))
                    .ok_or_else(|| format!("`short_side` {side} lies outside 16–8192 px"))
            })
            .transpose()?,
        overwrite: fields.flag("overwrite")?.unwrap_or(false),
    };
    fields.finish()?;
    Ok(Order::Export(order))
}

fn subtitles(mut fields: Fields) -> Parsed<Order> {
    let path = fields.needed_path("path")?;
    SubtitleFormat::for_path(&path)?;
    let order = SubtitlesOrder {
        path,
        layer: fields.layer("layer")?,
        overwrite: fields.flag("overwrite")?.unwrap_or(false),
    };
    fields.finish()?;
    Ok(Order::Subtitles(order))
}
