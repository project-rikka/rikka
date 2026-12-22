use rikka_assist_steps::{Fields, Parsed, point};
use rikka_types::Point;
use serde_json::Value as Json;

use crate::order::{FloodOrder, LayerRef, ObjectRef};
use crate::svg;
use crate::vocabulary::{FLOODS, SAMPLES};

const MOST_POINTS: usize = 20_000;

pub(super) fn layer_ref(value: &Json) -> Parsed<LayerRef> {
    if let Some(index) = value.as_u64().and_then(|index| u32::try_from(index).ok()) {
        return Ok(LayerRef::Index(index));
    }
    match value.as_str().map(str::trim) {
        Some(name) if !name.is_empty() => Ok(LayerRef::Name(name.to_owned())),
        _ => Err(format!(
            "{value} is no layer; give an index or exact name as Document lists it"
        )),
    }
}

pub(super) fn layer(fields: &mut Fields, name: &str) -> Parsed<Option<LayerRef>> {
    fields.read(name, layer_ref)
}

pub(super) fn object_ref(value: &Json) -> Parsed<ObjectRef> {
    match (value.as_u64(), value.as_str().map(str::trim)) {
        (Some(id), _) => Ok(ObjectRef::Id(id)),
        (_, Some(label)) if !label.is_empty() => Ok(ObjectRef::Label(label.to_owned())),
        _ => Err(format!(
            "{value} is no object; give its id, or the `as` of an earlier step"
        )),
    }
}

pub(super) fn sized(value: &Json) -> Parsed<[f32; 4]> {
    let area: Option<Vec<f32>> = value.as_array().and_then(|sides| {
        sides
            .iter()
            .map(|side| side.as_f64().map(|side| side as f32))
            .collect()
    });
    match area.as_deref() {
        Some(&[x, y, width, height]) if width > 0.0 && height > 0.0 => Ok([x, y, width, height]),
        _ => Err(format!(
            "{value} is no [x, y, width, height] with a positive size"
        )),
    }
}

pub(super) fn trail(value: &Json) -> Parsed<Vec<Point>> {
    match value.as_array() {
        Some(points) if (1..=MOST_POINTS).contains(&points.len()) => {
            points.iter().map(point).collect()
        }
        Some(points) => Err(format!(
            "give 1 to {MOST_POINTS} points, not {}",
            points.len()
        )),
        None => Err(format!("{value} is no [[x, y], …]")),
    }
}

pub(super) fn path(value: &Json) -> Parsed<rikka_image_edit::Path> {
    svg::path(value.as_str().unwrap_or_default())
}

pub(super) fn flood(fields: &mut Fields) -> Parsed<FloodOrder> {
    let at = fields.needed_point("at")?;
    if at.x < 0.0 || at.y < 0.0 {
        return Err(format!(
            "`at`: [{}, {}] lies outside the picture",
            at.x, at.y
        ));
    }
    Ok(FloodOrder {
        at: (at.x, at.y),
        tolerance: fields.percent("tolerance")?,
        mode: fields.choice("mode", &FLOODS)?,
        sample: fields.choice("sample", &SAMPLES)?,
        antialias: fields.flag("antialias")?,
    })
}

pub(super) fn degrees(fields: &mut Fields) -> Parsed<Option<f32>> {
    fields.number_in("degrees", -360.0..=360.0, "°")
}
