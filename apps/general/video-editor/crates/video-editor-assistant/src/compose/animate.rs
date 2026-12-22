use rikka_types::Point;
use video_editor_project::{
    AnimationPreset, ArtField, CameraField, Clip, Edit, KeyChange, KeyRef, KeysChange, Letters,
    LoopPreset, MixField, Order, PlacementField, Property, Source, TweenChange, Value,
};

use super::Working;
use crate::order::{AnimateStep, KeyValue, PresetChoice, Way};
use crate::time::Parsed;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Unit {
    Frame,
    Local,
    Percent,
    Plain,
    Color,
}

fn property(clip: &Clip, name: &str) -> Parsed<(Property, Unit)> {
    if let Some(rest) = name.strip_prefix("effect.") {
        let (slot, knob) = rest
            .split_once('.')
            .ok_or_else(|| format!("\"{name}\" names no effect knob; use effect.<slot>.<knob>"))?;
        let slot: usize = slot
            .parse()
            .ok()
            .filter(|slot| *slot >= 1)
            .ok_or_else(|| format!("\"{slot}\" is no slot; slots count from 1"))?;
        return Ok((
            Property::Effect {
                slot: slot - 1,
                knob: knob.to_owned(),
            },
            Unit::Plain,
        ));
    }
    let camera = matches!(clip.source(), Source::Camera(_));
    let property = Property::named(name, camera).ok_or_else(|| {
        format!(
            "\"{name}\" is no property of this {}; use {} or effect.<slot>.<knob>",
            match camera {
                true => "camera",
                false => "clip",
            },
            rikka_prompt::listed(Property::names(camera))
        )
    })?;
    let unit = unit(&property);
    Ok((property, unit))
}

fn unit(property: &Property) -> Unit {
    match property {
        Property::Placement(PlacementField::Position) | Property::Camera(CameraField::Interest) => {
            Unit::Frame
        }
        Property::Placement(PlacementField::Anchor) | Property::Art(ArtField::End) => Unit::Local,
        Property::Placement(
            PlacementField::Zoom | PlacementField::Aspect | PlacementField::Opacity,
        )
        | Property::Camera(CameraField::Zoom)
        | Property::Art(ArtField::Reveal)
        | Property::Mix(MixField::Volume | MixField::Pan) => Unit::Percent,
        Property::Art(ArtField::Fill | ArtField::Stroke | ArtField::Color) => Unit::Color,
        _ => Unit::Plain,
    }
}

fn value(working: &Working<'_>, unit: Unit, value: &KeyValue) -> Parsed<Value> {
    let centre = working.project.format().center();
    match (unit, value) {
        (Unit::Frame, KeyValue::Point(point)) => Ok(Value::Point(Point::new(
            point.x - centre.x,
            point.y - centre.y,
        ))),
        (Unit::Local, KeyValue::Point(point)) => Ok(Value::Point(*point)),
        (Unit::Percent, KeyValue::Number(number)) => Ok(Value::Scalar(number / 100.0)),
        (Unit::Plain, KeyValue::Number(number)) => Ok(Value::Scalar(*number)),
        (Unit::Color, KeyValue::Color(color)) => Ok(Value::Color(*color)),
        (Unit::Frame | Unit::Local, _) => Err("this property takes an [x, y] point".to_owned()),
        (Unit::Percent | Unit::Plain, _) => Err("this property takes a number".to_owned()),
        (Unit::Color, _) => Err("this property takes a #rrggbb color".to_owned()),
    }
}

pub(super) fn apply(working: &mut Working<'_>, step: &AnimateStep) -> Parsed<()> {
    match step {
        AnimateStep::Key {
            clip,
            property: name,
            keys,
        } => {
            let id = working.id(*clip)?;
            let (property, unit) = property(working.clip(id), name)?;
            let clock = working.clock();
            let mut frames = Vec::with_capacity(keys.len());
            for key in keys {
                let at = key.at.frame(&clock)?;
                let clip_ref = working.clip(id);
                if !clip_ref.covers(at) {
                    return Err(format!(
                        "{} lies outside c{} ({}–{})",
                        clock.timecode(at),
                        id.number(),
                        clock.timecode(clip_ref.start()),
                        clock.timecode(clip_ref.end())
                    ));
                }
                working.apply(&Edit::Key {
                    clip: id,
                    property: property.clone(),
                    change: KeyChange::Add { at },
                })?;
                if let Some(given) = &key.value {
                    let value = value(working, unit, given)?;
                    working.apply(&Edit::Key {
                        clip: id,
                        property: property.clone(),
                        change: KeyChange::Value { at, value },
                    })?;
                }
                if let Some(interpolation) = key.ease {
                    working.apply(&Edit::Keys {
                        clip: id,
                        keys: vec![KeyRef::new(property.clone(), at)],
                        change: KeysChange::Interpolate(interpolation),
                    })?;
                }
                frames.push(clock.timecode(at));
            }
            working.note(format!(
                "keyed {name} of c{} at {}",
                id.number(),
                frames.join(", ")
            ));
            let start = working.clip(id).start();
            working.show(start);
        }
        AnimateStep::Unkey {
            clip,
            property: name,
            at,
        } => {
            let id = working.id(*clip)?;
            let (property, _) = property(working.clip(id), name)?;
            let change = match at {
                Some(at) => KeyChange::Remove {
                    at: at.frame(&working.clock())?,
                },
                None => KeyChange::Clear,
            };
            working.apply(&Edit::Key {
                clip: id,
                property,
                change,
            })?;
            working.note(format!("removed {name} keys of c{}", id.number()));
        }
        AnimateStep::Tween {
            clip,
            on,
            ease,
            reverse,
        } => {
            let id = working.id(*clip)?;
            let mut changes = Vec::new();
            match on {
                Some(true) => changes.push(TweenChange::On),
                Some(false) => {
                    let clip = working.clip(id);
                    let at = match clip.covers(working.playhead) {
                        true => working.playhead,
                        false => clip.start(),
                    };
                    changes.push(TweenChange::Off { at });
                }
                None => {}
            }
            if let Some(easing) = ease {
                changes.push(TweenChange::Ease(*easing));
            }
            if *reverse {
                changes.push(TweenChange::Reverse);
            }
            if changes.is_empty() {
                return Err("give `on`, `ease` or `reverse`".to_owned());
            }
            for change in changes {
                working.apply(&Edit::Tween { clip: id, change })?;
            }
            let named = working.named(id);
            working.note(format!("changed the motion of {named}"));
        }
        AnimateStep::Preset {
            clip,
            way,
            choice,
            length,
            ease,
            strength,
            direction,
            letters,
        } => {
            let id = working.id(*clip)?;
            let clip_ref = working.clip(id);
            let is_text = clip_ref
                .art_at(clip_ref.start())
                .is_some_and(|art| art.lettering().is_some());
            if letters.flatten().is_some() && !is_text {
                return Err("only text animates letter by letter".to_owned());
            }
            let rate = working.project.rate();
            let length = length
                .as_ref()
                .map(|length| length.positive(rate))
                .transpose()?;
            let lettering = |delay: f32| Letters {
                delay,
                ..Letters::new(Order::Forward)
            };
            let mut presets = *clip_ref.animation_presets();
            match (way, choice) {
                (Way::In, PresetChoice::None) => presets.in_preset = None,
                (Way::Out, PresetChoice::None) => presets.out_preset = None,
                (Way::Loop, PresetChoice::None) => presets.loop_preset = None,
                (Way::In | Way::Out, PresetChoice::Enter(kind)) => {
                    let mut preset = match way {
                        Way::In => AnimationPreset::new_in(*kind),
                        _ => AnimationPreset::new_out(*kind),
                    };
                    if let Some(length) = length {
                        preset.length = length;
                    }
                    if let Some(easing) = ease {
                        preset.easing = *easing;
                    }
                    if let Some(strength) = strength {
                        preset.strength *= strength;
                    }
                    if let Some(direction) = direction {
                        preset.direction = *direction;
                    }
                    if let Some(letters) = letters {
                        preset.letters = letters.map(lettering);
                    }
                    match way {
                        Way::In => presets.in_preset = Some(preset),
                        _ => presets.out_preset = Some(preset),
                    }
                }
                (Way::Loop, PresetChoice::Repeat(kind)) => {
                    let mut preset = LoopPreset::new(*kind);
                    if let Some(length) = length {
                        preset.period = length;
                    }
                    if let Some(easing) = ease {
                        preset.easing = *easing;
                    }
                    if let Some(strength) = strength {
                        preset.strength *= strength;
                    }
                    if let Some(direction) = direction {
                        preset.direction = *direction;
                    }
                    if let Some(letters) = letters {
                        preset.letters = letters.map(lettering);
                    }
                    presets.loop_preset = Some(preset);
                }
                (Way::Loop, PresetChoice::Enter(_))
                | (Way::In | Way::Out, PresetChoice::Repeat(_)) => {
                    return Err("loops take loop kinds; in and out take entrance kinds".to_owned());
                }
            }
            working.apply(&Edit::AnimationPresets {
                clip: id,
                animation_presets: presets,
            })?;
            let named = working.named(id);
            working.note(format!("set the animation of {named}"));
            let start = working.clip(id).start();
            working.show(start);
        }
    }
    Ok(())
}
