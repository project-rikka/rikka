use paint_document::{Modify, Shape};
use rikka_assist_steps::{Fields, Parsed};

use super::common::{flood, layer, path, sized, trail};
use crate::order::SelectStep;
use crate::svg::outlines;
use crate::vocabulary::{COMBINES, FILL_RULES};

pub(super) fn step(kind: &str, fields: &mut Fields) -> Parsed<SelectStep> {
    let combine = fields.choice("combine", &COMBINES)?.unwrap_or_default();
    let shape = match kind {
        "rectangle" => {
            let [x, y, width, height] = fields.needed_read("rect", sized)?;
            Shape::rectangle(x, y, width, height)
        }
        "ellipse" => {
            let [x, y, width, height] = fields.needed_read("rect", sized)?;
            Shape::ellipse(x, y, width, height)
        }
        "polygon" => {
            let points = fields.needed_read("points", trail)?;
            if points.len() < 3 {
                return Err("`points`: a polygon takes three or more".to_owned());
            }
            let outline = points.into_iter().map(|point| (point.x, point.y));
            Shape::polygon([outline], Default::default())
        }
        "path" => {
            let rule = fields.choice("fill_rule", &FILL_RULES)?.unwrap_or_default();
            Shape::polygon(outlines(&fields.needed_read("d", path)?), rule)
        }
        _ => return other(kind, fields, combine),
    };
    Ok(SelectStep::Shape {
        shape: shape.anti_aliased(fields.flag("antialias")?.unwrap_or(true)),
        combine,
    })
}

fn other(kind: &str, fields: &mut Fields, combine: paint_document::Combine) -> Parsed<SelectStep> {
    Ok(match kind {
        "wand" => SelectStep::Wand {
            flood: flood(fields)?,
            combine,
        },
        "layer" => SelectStep::Layer {
            layer: layer(fields, "layer")?,
            combine,
        },
        "all" => SelectStep::All,
        "none" => SelectStep::Nothing,
        "invert" => SelectStep::Invert,
        "move" => {
            let offset = fields.needed_point("offset")?;
            SelectStep::Move {
                dx: offset.x.round() as i32,
                dy: offset.y.round() as i32,
            }
        }
        modify => {
            let by = fields
                .number_in("by", 0.0..=1000.0, " px")?
                .unwrap_or_default();
            let whole = by.round() as u32;
            SelectStep::Modify(match modify {
                "expand" => Modify::Expand(whole),
                "contract" => Modify::Contract(whole),
                "feather" => Modify::Feather(by),
                "border" => Modify::Border(whole.max(1)),
                _ => Modify::Smooth(whole),
            })
        }
    })
}
