use std::io::ErrorKind;
use std::path::Path;

use rikka_assist_steps::{Fields, Parsed, unknown};
use rikka_image_edit::{Intent, Profile, Resampling};
use serde_json::Value as Json;

use super::common::degrees;
use super::rect;
use crate::order::{CanvasStep, Cropping};
use crate::vocabulary::{ANCHORS, FLIPS, INTENTS, PROFILES, RESAMPLINGS, TURNS, names};

const MAX_ICC_BYTES: u64 = 16 << 20;

pub(super) fn step(kind: &str, fields: &mut Fields) -> Parsed<CanvasStep> {
    Ok(match kind {
        "crop" => CanvasStep::Crop(match fields.read("rect", whole_rect)? {
            Some(area) => Cropping::Rect(area),
            None => Cropping::Selection,
        }),
        "resize" => {
            let (width, height) = sides(fields)?;
            CanvasStep::Resize {
                width,
                height,
                resampling: fields
                    .choice("resampling", &RESAMPLINGS)?
                    .unwrap_or_default(),
            }
        }
        "extend" => {
            let (width, height) = sides(fields)?;
            CanvasStep::Extend {
                width,
                height,
                anchor: fields.choice("anchor", &ANCHORS)?.unwrap_or_default(),
                fill: fields.color("fill")?,
            }
        }
        "rotate" => CanvasStep::Rotate {
            degrees: degrees(fields)?.unwrap_or_default(),
            resampling: fields
                .choice("resampling", &RESAMPLINGS)?
                .unwrap_or(Resampling::Bicubic),
            fill: fields.color("fill")?,
        },
        "turn" => CanvasStep::Turn(fields.needed_choice("direction", &TURNS)?),
        "flip" => CanvasStep::Flip(fields.needed_choice("axis", &FLIPS)?),
        _ => CanvasStep::Convert {
            profile: fields.needed_read("profile", profile)?,
            intent: fields
                .choice("intent", &INTENTS)?
                .unwrap_or(Intent::RelativeColorimetric),
        },
    })
}

fn whole_rect(value: &Json) -> Parsed<crate::order::Rect> {
    let sides: [i64; 4] = serde_json::from_value(value.clone())
        .map_err(|_| format!("{value} is no [x, y, width, height] of whole pixels"))?;
    rect(sides, "it")
}

fn sides(fields: &mut Fields) -> Parsed<(Option<u32>, Option<u32>)> {
    match (
        fields.count_in("width", 1..=u32::MAX)?,
        fields.count_in("height", 1..=u32::MAX)?,
    ) {
        (None, None) => Err("give `width`, `height` or both".to_owned()),
        sides => Ok(sides),
    }
}

fn profile(value: &Json) -> Parsed<Profile> {
    let named = value.as_str().unwrap_or_default();
    if let Some((_, made)) = PROFILES.iter().find(|(name, _)| *name == named) {
        return Ok(made());
    }
    let path = Path::new(named);
    if !path.is_absolute() {
        return Err(format!(
            "{}, or the absolute path of an .icc file",
            unknown("profile", named, names(&PROFILES))
        ));
    }
    let bytes =
        rikka_fs::read_at_most(path, MAX_ICC_BYTES).map_err(|error| match error.kind() {
            ErrorKind::FileTooLarge => format!("{named} is too large for a color profile"),
            _ => format!("{named} cannot be read: {error}"),
        })?;
    Profile::from_icc(bytes).map_err(|error| format!("{named} is no color profile: {error}"))
}
