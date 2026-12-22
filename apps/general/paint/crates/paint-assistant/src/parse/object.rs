use rikka_assist_steps::{Fields, Parsed};
use rikka_types::Point;
use serde_json::Value as Json;

use super::common::{degrees, layer, object_ref, sized};
use super::draw::{letters, placing, width};
use crate::object_change::ObjectChange;
use crate::order::{ObjectRef, ObjectStep};
use crate::vocabulary::STACKINGS;

const STEP: f32 = 10.0;

pub(super) fn step(kind: &str, fields: &mut Fields) -> Parsed<ObjectStep> {
    Ok(match kind {
        "set" => ObjectStep::Set {
            object: fields.needed_read("object", object_ref)?,
            change: Box::new(change(fields)?),
        },
        "rasterize" => ObjectStep::Rasterize {
            layer: layer(fields, "layer")?,
        },
        _ => several(kind, fields)?,
    })
}

fn several(kind: &str, fields: &mut Fields) -> Parsed<ObjectStep> {
    let objects = fields.needed_read("objects", objects)?;
    Ok(match kind {
        "move" => ObjectStep::Move {
            objects,
            offset: fields.needed_point("offset")?,
        },
        "rotate" => ObjectStep::Rotate {
            objects,
            degrees: degrees(fields)?.unwrap_or_default(),
            around: fields.point("around")?,
        },
        "duplicate" => ObjectStep::Duplicate {
            objects,
            offset: fields.point("offset")?.unwrap_or(Point::new(STEP, STEP)),
            label: fields.name("as")?,
        },
        "stack" => ObjectStep::Stack {
            objects,
            to: fields.needed_choice("to", &STACKINGS)?,
        },
        _ => ObjectStep::Delete { objects },
    })
}

fn objects(value: &Json) -> Parsed<Vec<ObjectRef>> {
    match value.as_array() {
        Some(objects) if !objects.is_empty() => objects.iter().map(object_ref).collect(),
        _ => Err(format!("{value} is no list of objects")),
    }
}

fn change(fields: &mut Fields) -> Parsed<ObjectChange> {
    let change = ObjectChange {
        rect: fields.read("rect", sized)?,
        angle: fields.number("angle")?,
        radius: fields.number_in("radius", 0.0..=100_000.0, " px")?,
        fill: fields.optional_color("fill")?,
        stroke: fields.optional_color("stroke")?,
        width: width(fields)?,
        from: fields.point("from")?,
        to: fields.point("to")?,
        letters: letters(fields)?,
        place: placing(fields)?,
    };
    match change == ObjectChange::default() {
        true => Err("give the fields to change".to_owned()),
        false => Ok(change),
    }
}
