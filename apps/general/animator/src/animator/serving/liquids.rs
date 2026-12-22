use animator_assistant::{BoneRef, LiquidChange, LiquidShape, LiquidStep, SpotChange};
use animator_cast::Subject;
use animator_fluid::{
    Anchor, Emitter, EmitterId, EmitterSetting, EmitterValue, Pour, Shape, ValueKind,
};
use serde_json::{Value as Json, json};

use super::look::curve_of;
use super::{Outcome, ServeError, round, rounded};
use crate::animator::Animator;

const SKIN: &str = "skin";

fn range_of(setting: EmitterSetting) -> String {
    match setting.kind() {
        ValueKind::Amount { min, max } => format!("{min} to {max}"),
        ValueKind::Angle { min, max } => format!("{min}° to {max}°"),
        ValueKind::Position | ValueKind::Color => "three numbers".to_owned(),
    }
}

impl Animator {
    pub(super) fn change_liquid(&mut self, step: LiquidStep) -> Outcome {
        match step {
            LiquidStep::Add { name, change } => {
                self.free_name(&name)?;
                let id = self.pour_new(name);
                self.set_liquid(id, *change)
            }
            LiquidStep::Set { liquid, change } => {
                let id = self.liquid_called(&liquid)?;
                self.set_liquid(id, *change)
            }
            LiquidStep::Remove { liquid } => {
                let id = self.liquid_called(&liquid)?;
                self.replace(Subject::Emitter(id), None);
                Ok(Json::Null)
            }
        }
    }

    fn shape_of(
        &self,
        standing: &Shape,
        shape: Option<LiquidShape>,
        size: Option<f32>,
    ) -> Result<Shape, ServeError> {
        let shape = match shape {
            None => standing.clone(),
            Some(LiquidShape::Stream) => Shape::Stream,
            Some(LiquidShape::Shower) => Shape::Shower,
            Some(LiquidShape::Drip) => Shape::Drip,
            Some(LiquidShape::Blob) => match standing {
                Shape::Blob { .. } => standing.clone(),
                _ => Shape::blob(),
            },
            Some(LiquidShape::Surface { figure }) => {
                let id = self.figure_called(&figure)?;
                let held = self.cast.figure(id).ok_or(ServeError::NoFigures)?;
                let skin: Vec<u32> = (0..held.model.materials.len() as u32)
                    .filter(|material| held.material_class(*material) == Some(SKIN))
                    .collect();
                if skin.is_empty() {
                    return Err(ServeError::NoSkin { figure });
                }
                Shape::surface(held.name.clone(), skin)
            }
        };
        match (shape, size) {
            (Shape::Blob { .. }, Some(size)) => Ok(Shape::Blob { size }),
            (_, Some(_)) => Err(ServeError::NoBlob),
            (shape, None) => Ok(shape),
        }
    }

    fn anchor_of(&self, on: &Option<Option<BoneRef>>) -> Result<Option<Anchor>, ServeError> {
        Ok(match on {
            None => None,
            Some(None) => Some(Anchor::World),
            Some(Some(bone)) => {
                let (_, anchor) = self.bone_called(bone)?;
                Some(Anchor::bone(anchor.figure, anchor.bone))
            }
        })
    }

    fn set_liquid(&mut self, id: EmitterId, change: LiquidChange) -> Outcome {
        let Some(standing) = self.cast.emitter(id).cloned() else {
            return Ok(Json::Null);
        };
        let shape = self.shape_of(&standing.shape, change.shape, change.size)?;
        let aim = change.aim.unwrap_or(standing.aim);
        let pour = Pour::checked(
            change.start.unwrap_or(standing.pour.start()),
            change.length.unwrap_or(standing.pour.length()),
        )
        .ok_or(ServeError::BadPour)?;
        let launch = self.anchor_of(&change.launch.on)?;
        let target = self.anchor_of(&change.target.on)?;
        let spot = |setting: EmitterSetting, spot: &SpotChange| {
            spot.at.map(|at| (setting, EmitterValue::Three(at)))
        };
        let values: Vec<(EmitterSetting, EmitterValue)> = change
            .levels
            .iter()
            .map(|(setting, value)| (*setting, EmitterValue::Number(*value)))
            .chain(spot(EmitterSetting::Launch, &change.launch))
            .chain(spot(EmitterSetting::Target, &change.target))
            .collect();
        for (setting, value) in &values {
            if !setting.applies(&shape, aim) {
                return Err(ServeError::IdleSetting {
                    shape: shape.id(),
                    setting: setting.id(),
                });
            }
            if !setting.kind().fits(*value) {
                return Err(ServeError::LiquidRange {
                    setting: setting.id(),
                    value: value.number().unwrap_or_default(),
                    range: range_of(*setting),
                });
            }
        }
        self.update::<Emitter>(Subject::Emitter(id), |emitter| {
            emitter.shape = shape;
            emitter.aim = aim;
            emitter.pour = pour;
            if let Some(preset) = change.preset {
                emitter.liquid.choose(preset);
            }
            if let Some(launch) = launch {
                emitter.launch.anchor = launch;
            }
            if let Some(target) = target {
                emitter.target.anchor = target;
            }
        });
        self.set_values(id, &values, change.frame, change.curve);
        Ok(Json::Null)
    }

    pub(super) fn describe_liquid(&self, emitter: &Emitter, frame: u32) -> Json {
        let spot = |setting: EmitterSetting| {
            let anchor = match emitter.spot(setting).map(|spot| &spot.anchor) {
                Some(Anchor::Bone { figure, bone }) => json!({ "figure": figure, "bone": bone }),
                Some(Anchor::World) | None => Json::Null,
            };
            json!({ "at": value_json(emitter.value_at(setting, frame as f32)), "on": anchor })
        };
        let mut described = json!({
            "name": emitter.name,
            "shape": emitter.shape.id(),
            "preset": emitter.liquid.preset().id(),
            "aim": emitter.aim.id(),
            "start": emitter.pour.start(),
            "length": emitter.pour.length(),
        });
        match &emitter.shape {
            Shape::Blob { size } => described["size"] = round(*size),
            Shape::Surface { figure, .. } => described["figure"] = json!(figure),
            Shape::Stream | Shape::Shower | Shape::Drip => {}
        }
        for setting in emitter.rows() {
            match setting {
                EmitterSetting::Launch | EmitterSetting::Target => {
                    described[setting.id()] = spot(setting);
                }
                _ => {
                    described["values"][setting.id()] =
                        value_json(emitter.value_at(setting, frame as f32));
                }
            }
        }
        described
    }
}

pub(super) fn liquid_key(key: &animator_fluid::EmitterKey) -> Json {
    json!({
        "lane": key.setting.id(),
        "frame": key.frame,
        "value": value_json(key.value),
        "curve": curve_of(key.curve),
    })
}

fn value_json(value: EmitterValue) -> Json {
    match value {
        EmitterValue::Number(number) => round(number),
        EmitterValue::Three(three) => rounded(three.into()),
    }
}
