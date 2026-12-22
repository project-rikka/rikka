use std::path::PathBuf;

use animator_library::Shelf;
use rikka_assist_steps::{Fields, Parsed, unknown};
use serde_json::Value as Json;

use crate::parse::{self, EXPORT_FORMATS};
use crate::request::{
    Aspect, ExportRequest, ExportSpan, HistoryRequest, ImportFile, ImportRole, InspectRequest,
    LibraryQuery, MotionExport, RenderView, TimelineRequest, ToolRequest, VideoExport,
};

pub(crate) const ASPECTS: [(&str, Aspect); 6] = [
    ("pose", Aspect::Pose),
    ("bones", Aspect::Bones),
    ("cloth", Aspect::Cloth),
    ("outfit", Aspect::Outfit),
    ("holds", Aspect::Holds),
    ("keys", Aspect::Keys),
];
pub(crate) const SHELVES: [(&str, Shelf); 6] = [
    ("models", Shelf::Models),
    ("motions", Shelf::Motions),
    ("cameras", Shelf::Cameras),
    ("stages", Shelf::Stages),
    ("accessories", Shelf::Accessories),
    ("music", Shelf::Music),
];
pub(crate) const ROLES: [(&str, ImportRole); 4] = [
    ("figure", ImportRole::Figure),
    ("stage", ImportRole::Stage),
    ("accessory", ImportRole::Accessory),
    ("motion", ImportRole::Motion),
];
pub(crate) const ACTIONS: [&str; 3] = ["list", "undo", "redo"];
pub(crate) const TARGETS: [&str; 4] = ["video", "picture", "sound", "motion"];
pub(crate) const PROJECTIONS: [&str; 4] = ["standard", "360", "360-3d", "vr180"];
const MOST_FILES: usize = 32;

pub(crate) fn scene(input: Json) -> Parsed<ToolRequest> {
    Fields::of(input, &[], "Scene")?;
    Ok(ToolRequest::Scene)
}

pub(crate) fn inspect(input: Json) -> Parsed<ToolRequest> {
    let mut fields = Fields::of(input, &["subject", "aspects", "frame"], "Inspect")?;
    let aspects = fields
        .take::<Vec<String>>("aspects")?
        .unwrap_or_default()
        .iter()
        .map(|asked| {
            ASPECTS
                .iter()
                .find(|(name, _)| name == asked)
                .map(|(_, aspect)| *aspect)
                .ok_or_else(|| unknown("aspect", asked, ASPECTS.map(|(name, _)| name)))
        })
        .collect::<Parsed<Vec<Aspect>>>()?;
    Ok(ToolRequest::Inspect(InspectRequest {
        subject: fields.needed_text("subject")?,
        aspects,
        frame: fields.count("frame")?,
    }))
}

pub(crate) fn library(input: Json) -> Parsed<ToolRequest> {
    let mut fields = Fields::of(input, &["shelf", "search"], "Library")?;
    Ok(ToolRequest::Library(LibraryQuery {
        shelf: fields.choice("shelf", &SHELVES)?,
        search: fields.name("search")?,
    }))
}

pub(crate) fn timeline(input: Json) -> Parsed<ToolRequest> {
    let mut fields = Fields::of(input, &["frame", "play", "subject"], "Timeline")?;
    Ok(ToolRequest::Timeline(TimelineRequest {
        frame: fields.count("frame")?,
        play: fields.flag("play")?,
        subject: fields.name("subject")?,
    }))
}

pub(crate) fn history(input: Json) -> Parsed<ToolRequest> {
    let mut fields = Fields::of(input, &["action", "steps"], "History")?;
    let steps = fields
        .read("steps", |value| match value.as_u64() {
            Some(steps @ 1..=100) => Ok(steps as u32),
            _ => Err(format!("{value} is no count from 1 to 100")),
        })?
        .unwrap_or(1);
    let action = fields.needed_text("action")?;
    Ok(ToolRequest::History(match action.as_str() {
        "list" => HistoryRequest::List,
        "undo" => HistoryRequest::Undo(steps),
        "redo" => HistoryRequest::Redo(steps),
        other => return Err(unknown("action", other, ACTIONS)),
    }))
}

pub(crate) fn import(input: Json) -> Parsed<ToolRequest> {
    let mut fields = Fields::of(input, &["files"], "Import")?;
    let files = fields.array("files")?.unwrap_or_default();
    if files.is_empty() || files.len() > MOST_FILES {
        return Err(format!("`files` takes 1 to {MOST_FILES} files"));
    }
    files
        .into_iter()
        .enumerate()
        .map(|(index, file)| {
            import_file(file).map_err(|reason| format!("file {}: {reason}", index + 1))
        })
        .collect::<Parsed<Vec<ImportFile>>>()
        .map(ToolRequest::Import)
}

fn import_file(value: Json) -> Parsed<ImportFile> {
    let mut fields = Fields::of(value, &["path", "as", "onto", "member", "clip"], "a file")?;
    let path = fields.needed_path("path")?;
    if !path.is_file() {
        return Err(format!("there is no file at {}", path.display()));
    }
    Ok(ImportFile {
        path,
        role: fields.choice("as", &ROLES)?,
        onto: fields.name("onto")?,
        member: fields.name("member")?,
        clip: fields.whole("clip")?.map(|clip| clip as usize),
    })
}

pub(crate) fn remove_figure(input: Json) -> Parsed<ToolRequest> {
    let mut fields = Fields::of(input, &["figure"], "RemoveFigure")?;
    Ok(ToolRequest::RemoveFigure {
        figure: fields.needed_text("figure")?,
    })
}

pub(crate) fn new(input: Json) -> Parsed<ToolRequest> {
    let mut fields = Fields::of(input, &["discard"], "New")?;
    Ok(ToolRequest::New {
        discard: fields.flag("discard")?.unwrap_or_default(),
    })
}

pub(crate) fn open(input: Json) -> Parsed<ToolRequest> {
    let mut fields = Fields::of(input, &["path", "discard"], "Open")?;
    Ok(ToolRequest::Open {
        path: fields.needed_path("path")?,
        discard: fields.flag("discard")?.unwrap_or_default(),
    })
}

pub(crate) fn save(input: Json) -> Parsed<ToolRequest> {
    let mut fields = Fields::of(input, &["path"], "Save")?;
    Ok(ToolRequest::Save {
        path: fields.path("path")?,
    })
}

pub(crate) fn render(input: Json) -> Parsed<ToolRequest> {
    parse::render(input)
        .map(ToolRequest::Render)
        .map_err(|error| error.to_string())
}

pub(crate) fn export(input: Json) -> Parsed<ToolRequest> {
    let mut fields = Fields::of(
        input,
        &[
            "target",
            "path",
            "from",
            "to",
            "fps",
            "quality",
            "projection",
            "sound",
            "frame",
            "camera",
            "subject",
            "format",
            "meshes",
        ],
        "Export",
    )?;
    let target = fields.needed_text("target")?;
    let path = fields.needed_path("path")?;
    let request = match target.as_str() {
        "video" => ExportRequest::Video(VideoExport {
            path: with_extension(path, &["mp4", "mov", "mkv"])?,
            span: span(&mut fields)?,
            fps: fields.read("fps", |value| match value {
                Json::Number(fps) => Ok(fps.to_string()),
                other => Err(format!("{other} is no frame rate")),
            })?,
            quality: fields
                .number_in("quality", 1.0..=100.0, "")?
                .map(|quality| quality.round() as u8),
            projection: fields.name("projection")?,
            sound: fields.flag("sound")?,
        }),
        "sound" => ExportRequest::Sound {
            path: with_extension(path, &["wav", "m4a"])?,
            span: span(&mut fields)?,
        },
        "picture" => ExportRequest::Picture {
            path: with_extension(path, &["png"])?,
            frame: fields.count("frame")?,
            view: fields
                .read("camera", |camera| {
                    parse::view(camera).map_err(|error| error.to_string())
                })?
                .unwrap_or(RenderView::Film),
        },
        "motion" => {
            let format = fields.needed_text("format")?;
            if !EXPORT_FORMATS.contains(&format.as_str()) {
                return Err(unknown("format", &format, EXPORT_FORMATS));
            }
            ExportRequest::Motion(MotionExport {
                subject: fields.needed_text("subject")?,
                format,
                path,
                meshes: fields.flag("meshes")?.unwrap_or_default(),
            })
        }
        other => return Err(unknown("target", other, TARGETS)),
    };
    fields.finish()?;
    Ok(ToolRequest::Export(request))
}

fn span(fields: &mut Fields) -> Parsed<ExportSpan> {
    let span = ExportSpan {
        from: fields.count("from")?,
        to: fields.count("to")?,
    };
    match (span.from, span.to) {
        (Some(from), Some(to)) if from > to => Err(format!("frames {from} to {to} hold nothing")),
        _ => Ok(span),
    }
}

fn with_extension(path: PathBuf, known: &[&str]) -> Parsed<PathBuf> {
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase);
    match extension.is_some_and(|extension| known.contains(&extension.as_str())) {
        true => Ok(path),
        false => Err(format!(
            "`path` ends in {}",
            known
                .iter()
                .map(|extension| format!(".{extension}"))
                .collect::<Vec<String>>()
                .join(", ")
        )),
    }
}
