use paint_document::PlacedImage;
use rikka_assist_steps::{Fields, Parsed, point};
use rikka_image_edit::Resampling;
use rikka_types::Point;
use serde_json::Value as Json;

use super::common::{degrees, layer, sized};
use crate::order::{LayerLook, LayerStep, LayerTransform, Moving};
use crate::vocabulary::{BLENDS, FITS, RESAMPLINGS};

const MOST_SCALE: f32 = 100.0;

pub(super) fn step(kind: &str, fields: &mut Fields) -> Parsed<LayerStep> {
    if kind == "new" {
        return Ok(LayerStep::New {
            name: fields.name("name")?.ok_or("layer.new needs `name`")?,
            above: layer(fields, "above")?,
        });
    }
    if kind == "place" {
        return placed(fields);
    }
    if kind == "from_background" {
        return Ok(LayerStep::FromBackground {
            name: fields.name("name")?,
        });
    }
    let layer = layer(fields, "layer")?;
    Ok(match kind {
        "transform" => LayerStep::Transform {
            layer,
            transform: transform(fields)?,
        },
        "duplicate" => LayerStep::Duplicate {
            layer,
            name: fields.name("name")?,
        },
        "delete" => LayerStep::Delete { layer },
        "move" => LayerStep::Move {
            layer,
            to: moving(fields)?,
        },
        "merge_down" => LayerStep::MergeDown { layer },
        "merge_visible" => LayerStep::MergeVisible,
        "flatten" => LayerStep::Flatten,
        _ => {
            let look = LayerLook {
                name: fields.name("name")?,
                visible: fields.flag("visible")?,
                opacity: fields.percent("opacity")?,
                blend: fields.choice("blend", &BLENDS)?,
            };
            if look == LayerLook::default() {
                return Err("give `name`, `visible`, `opacity` or `blend`".to_owned());
            }
            LayerStep::Restyle { layer, look }
        }
    })
}

fn placed(fields: &mut Fields) -> Parsed<LayerStep> {
    let path = fields.needed_path("path")?;
    if !path.is_file() {
        return Err(format!("`path`: there is no file at {}", path.display()));
    }
    let name = match fields.name("name")? {
        Some(name) => name,
        None => path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
    };
    let image = PlacedImage {
        area: fields.read("rect", sized)?,
        fit: fields.choice("fit", &FITS)?.unwrap_or_default(),
        ..PlacedImage::new(path, name)
    };
    Ok(LayerStep::Place {
        above: layer(fields, "above")?,
        image,
    })
}

fn transform(fields: &mut Fields) -> Parsed<LayerTransform> {
    let transform = LayerTransform {
        scale: fields.read("scale", scale)?.unwrap_or((1.0, 1.0)),
        degrees: degrees(fields)?.unwrap_or_default(),
        offset: fields.point("move")?.unwrap_or(Point::ZERO),
        around: fields.point("around")?,
        resampling: fields
            .choice("resampling", &RESAMPLINGS)?
            .unwrap_or(Resampling::Bicubic),
    };
    match transform.scale == (1.0, 1.0)
        && transform.degrees == 0.0
        && transform.offset == Point::ZERO
    {
        true => Err("give `move`, `scale` or `degrees`".to_owned()),
        false => Ok(transform),
    }
}

fn scale(value: &Json) -> Parsed<(f32, f32)> {
    let (across, down) = match value.as_f64() {
        Some(percent) => (percent as f32, percent as f32),
        None => {
            let sides = point(value)
                .map_err(|_| format!("{value} is no percentage and no [across %, down %]"))?;
            (sides.x, sides.y)
        }
    };
    let fits = |percent: f32| percent != 0.0 && percent.abs() <= MOST_SCALE * 100.0;
    match fits(across) && fits(down) {
        true => Ok((across / 100.0, down / 100.0)),
        false => Err(format!(
            "{value} is out of reach; use percentages up to {} and not 0, negative to mirror",
            MOST_SCALE * 100.0
        )),
    }
}

fn moving(fields: &mut Fields) -> Parsed<Moving> {
    let by = fields.read("by", |value| {
        value
            .as_i64()
            .and_then(|by| i32::try_from(by).ok())
            .filter(|by| *by != 0)
            .ok_or_else(|| format!("{value} is no count of steps, positive up"))
    })?;
    let places = [
        layer(fields, "above")?.map(Moving::Above),
        layer(fields, "below")?.map(Moving::Below),
        layer(fields, "into")?.map(Moving::Into),
        by.map(Moving::By),
    ];
    let mut given = places.into_iter().flatten();
    match (given.next(), given.next()) {
        (Some(to), None) => Ok(to),
        _ => Err("give one of `above`, `below`, `into` or `by`".to_owned()),
    }
}
