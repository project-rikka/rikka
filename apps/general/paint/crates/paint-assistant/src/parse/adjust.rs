use rikka_assist_steps::{Fields, Parsed};
use serde_json::Value as Json;

use super::common::{layer, path, sized};
use crate::effects;
use crate::masking::{MaskOrder, MaskShape};
use crate::order::AdjustStep;
use crate::vocabulary::FILL_RULES;

const MASK: [&str; 6] = ["rect", "ellipse", "path", "fill_rule", "feather", "invert"];

pub(super) fn step(fields: &mut Fields) -> Parsed<AdjustStep> {
    let effect = fields.needed_text("effect")?;
    let params = fields.object("params")?.unwrap_or_default();
    Ok(AdjustStep {
        recipe: effects::adjustment(&effect, params)?,
        layer: layer(fields, "layer")?,
        mask: fields.read("mask", mask)?,
    })
}

fn mask(value: &Json) -> Parsed<MaskOrder> {
    let mut fields = Fields::of(value.clone(), &MASK, "a mask")?;
    let rule = fields.choice("fill_rule", &FILL_RULES)?.unwrap_or_default();
    let shapes = [
        fields.read("rect", sized)?.map(MaskShape::Rectangle),
        fields.read("ellipse", sized)?.map(MaskShape::Ellipse),
        fields
            .read("path", path)?
            .map(|path| MaskShape::Path(path, rule)),
    ];
    let mut shapes = shapes.into_iter().flatten();
    let (Some(shape), None) = (shapes.next(), shapes.next()) else {
        return Err("a mask is exactly one of `rect`, `ellipse` or `path`".to_owned());
    };
    Ok(MaskOrder {
        shape,
        feather: fields
            .number_in("feather", 0.0..=1000.0, " px")?
            .unwrap_or_default(),
        invert: fields.flag("invert")?.unwrap_or_default(),
    })
}
