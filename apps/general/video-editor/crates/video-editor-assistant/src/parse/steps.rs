use std::ops::RangeInclusive;

use rikka_assist_steps::{Fields, Parsed, color, point};
use rikka_effects::Kind;
use serde_json::Value as Json;
use video_editor_project::{Placing, Rate, Streams};

use super::fields::EditorFields;
use crate::order::{
    AnimateStep, BandLook, CameraLook, Caption, Change, ClipRef, Ducking, EditStep, EffectStep,
    Excerpt, FootageLook, ItemStep, KeyOrder, KeyValue, MarkerLook, MarkerStep, Place,
    PresetChoice, RegionLook, Retune, ShadowLook, ShapeLook, Shift, SoundStep, Step, Stroke,
    TextLook, Timing, TransitionStep, TransitionTuning, Way,
};
use crate::steps::STEPS;
use crate::subtitles;
use crate::time::{Length, Span, Time};
use crate::vocabulary::{
    ALIGNMENTS, ALIGNS, ANIMATIONS, ATTRIBUTES, DIRECTIONS, EASINGS, EDGES, FADE_SHAPES,
    INTERPOLATIONS, KEY_FITS, LOOPS, MARKER_COLORS, PLACINGS, SHAPES, STREAMS, TRANSITIONS,
};

const SIDES: RangeInclusive<u32> = 16..=8192;
const DEFAULT_DUCK: f32 = -12.0;
const DEFAULT_LUFS: f32 = -14.0;
const DEFAULT_RAMP: f64 = 0.3;

/// The changes one step asks for.
pub(super) fn step(fields: &mut Fields) -> Parsed<Step> {
    let op = STEPS
        .iter()
        .map(rikka_assist_steps::Op::name)
        .find(|op| *op == fields.what())
        .unwrap_or_default();
    let (family, kind) = op.split_once('.').unwrap_or((op, ""));
    let changes = match family {
        "clip" | "media" => vec![Change::Edit(edit(kind, fields)?)],
        "timeline" => vec![timeline(kind, fields)?],
        "item" => items(kind, fields)?,
        "effect" => vec![Change::Effect(effect(kind, fields)?)],
        "animate" => animate(kind, fields)?,
        "transition" => transition(kind, fields)?,
        "sound" => vec![Change::Sound(sound(kind, fields)?)],
        _ => vec![Change::Marker(marker(kind, fields)?)],
    };
    Ok(Step { op, changes })
}

fn each(clips: Vec<ClipRef>, change: impl Fn(ClipRef) -> Change) -> Vec<Change> {
    clips.into_iter().map(change).collect()
}

fn shift(fields: &mut Fields) -> Parsed<Option<Shift>> {
    match (fields.length("by")?, fields.time("to")?) {
        (Some(_), Some(_)) => Err("give `by` or `to`, not both".to_owned()),
        (Some(by), None) => Ok(Some(Shift::By(by))),
        (None, Some(to)) => Ok(Some(Shift::To(to))),
        (None, None) => Ok(None),
    }
}

fn needed_shift(fields: &mut Fields) -> Parsed<Shift> {
    shift(fields)?.ok_or_else(|| "give `by` or `to`".to_owned())
}

fn edit(kind: &str, fields: &mut Fields) -> Parsed<EditStep> {
    Ok(match kind {
        "lay" => EditStep::Lay {
            excerpts: fields
                .array("excerpts")?
                .ok_or("give `excerpts`")?
                .into_iter()
                .enumerate()
                .map(|(index, excerpt)| {
                    self::excerpt(excerpt)
                        .map_err(|reason| format!("excerpt {}: {reason}", index + 1))
                })
                .collect::<Parsed<Vec<_>>>()?,
            at: fields.time("at")?.unwrap_or(Time::End),
            layer: fields.layer("layer")?.unwrap_or(0),
            placing: fields
                .pick("placing", &PLACINGS)?
                .unwrap_or(Placing::Overwrite),
        },
        "move" => EditStep::Move {
            targets: fields.targets()?,
            shift: shift(fields)?,
            layers: layers(fields)?,
        },
        "trim" => EditStep::Trim {
            targets: fields.targets()?,
            edge: fields.needed_pick("edge", &EDGES)?,
            shift: needed_shift(fields)?,
            ripple: fields.flag("ripple")?.unwrap_or(false),
        },
        "roll" => EditStep::Roll {
            targets: fields.targets()?,
            edge: fields.needed_pick("edge", &EDGES)?,
            shift: needed_shift(fields)?,
        },
        "slip" => EditStep::Slip {
            targets: fields.targets()?,
            by: fields.needed_length("by")?,
        },
        "slide" => EditStep::Slide {
            targets: fields.targets()?,
            by: fields.needed_length("by")?,
        },
        "split" => EditStep::Split {
            targets: match fields.has("clips") {
                true => Some(fields.targets()?),
                false => None,
            },
            at: fields.time("at")?.unwrap_or(Time::Playhead),
        },
        "delete" => EditStep::Delete {
            targets: fields.targets()?,
            ripple: fields.flag("ripple")?.unwrap_or(false),
        },
        "speed" => EditStep::Speed {
            targets: fields.targets()?,
            percent: fields.needed_number("percent")?,
        },
        "detach" => EditStep::Detach {
            clips: fields.needed_clips()?,
        },
        "link" => EditStep::Link {
            clips: fields.needed_clips()?,
        },
        "unlink" => EditStep::Unlink {
            clips: fields.needed_clips()?,
        },
        "copy" => EditStep::Copy {
            clips: fields.needed_clips()?,
            at: fields.needed_read("at", Time::parse)?,
            layers: layers(fields)?,
            label: fields.name("as")?,
        },
        "paste" => EditStep::Paste {
            from: fields.needed_clip("from")?,
            clips: fields.needed_clips()?,
            attributes: fields.read("attributes", |value| {
                value
                    .as_array()
                    .ok_or_else(|| format!("takes a list, not {value}"))?
                    .iter()
                    .map(|name| ATTRIBUTES.find(name.as_str().unwrap_or_default()))
                    .collect()
            })?,
            keys: fields.pick("keys", &KEY_FITS)?.unwrap_or_default(),
        },
        _ => EditStep::Replace {
            media: fields.media("media")?,
            with: fields.media("with")?,
        },
    })
}

fn layers(fields: &mut Fields) -> Parsed<i32> {
    i32::try_from(fields.integer("layers")?.unwrap_or(0))
        .map_err(|_| "`layers` is far beyond any layer".to_owned())
}

fn timeline(kind: &str, fields: &mut Fields) -> Parsed<Change> {
    let at = fields.time("at")?.unwrap_or(Time::Playhead);
    Ok(match kind {
        "extract" => Change::Edit(EditStep::Extract {
            spans: fields
                .array("spans")?
                .unwrap_or_default()
                .into_iter()
                .map(span)
                .collect::<Parsed<Vec<_>>>()?,
        }),
        "format" => Change::Edit(EditStep::Format {
            width: fields.count_in("width", SIDES)?,
            height: fields.count_in("height", SIDES)?,
            rate: fields.read("fps", rate)?,
        }),
        "layer" => Change::Edit(EditStep::Layer {
            layer: fields.layer("layer")?.unwrap_or_default(),
            shown: fields.flag("shown")?,
            locked: fields.flag("locked")?,
        }),
        "mark_in" => Change::Marker(MarkerStep::MarkIn(at)),
        "mark_out" => Change::Marker(MarkerStep::MarkOut(at)),
        _ => Change::Marker(MarkerStep::ClearMarks),
    })
}

fn rate(value: &Json) -> Parsed<Rate> {
    let fps = value.as_f64().unwrap_or_default();
    Rate::COMMON
        .into_iter()
        .find(|rate| (rate.per_second() - fps).abs() < 0.01)
        .ok_or_else(|| {
            format!(
                "{value} is no common rate; use {}",
                Rate::COMMON
                    .iter()
                    .map(|rate| rikka_prompt::number(rate.per_second()))
                    .collect::<Vec<String>>()
                    .join(", ")
            )
        })
}

fn excerpt(value: Json) -> Parsed<Excerpt> {
    let mut fields = Fields::of(
        value,
        &["media", "from", "to", "streams", "as"],
        "an excerpt",
    )?;
    let excerpt = Excerpt {
        media: fields.media("media")?,
        from: fields.time("from")?.unwrap_or(Time::Start),
        to: fields.time("to")?.unwrap_or(Time::End),
        streams: fields.pick("streams", &STREAMS)?.unwrap_or(Streams::Both),
        label: fields.name("as")?,
    };
    fields.finish()?;
    Ok(excerpt)
}

fn span(value: Json) -> Parsed<Span> {
    let mut fields = Fields::of(value, &["from", "to"], "a span")?;
    let span = Span {
        from: fields.needed_read("from", Time::parse)?,
        to: fields.needed_read("to", Time::parse)?,
    };
    fields.finish()?;
    Ok(span)
}

fn timing(fields: &mut Fields) -> Parsed<Timing> {
    let timing = Timing {
        at: fields.time("at")?.unwrap_or(Time::Playhead),
        until: fields.time("until")?,
        length: fields.length("length")?,
        layer: fields.layer("layer")?,
        label: fields.name("as")?,
    };
    match (&timing.until, &timing.length) {
        (Some(_), Some(_)) => Err("give `until` or `length`, not both".to_owned()),
        _ => Ok(timing),
    }
}

fn percent(fields: &mut Fields, name: &str) -> Parsed<Option<f32>> {
    Ok(fields.number(name)?.map(|value| value / 100.0))
}

fn place(fields: &mut Fields) -> Parsed<Place> {
    Ok(Place {
        position: fields.point("position")?,
        anchor: fields.point("anchor")?,
        zoom: percent(fields, "zoom")?,
        aspect: percent(fields, "aspect")?,
        rotation: fields.number("rotation")?,
        opacity: percent(fields, "opacity")?,
        three_d: fields.flag("three_d")?,
        depth: fields.number("depth")?,
        tilt_x: fields.number("tilt_x")?,
        tilt_y: fields.number("tilt_y")?,
    })
}

fn stroke(value: Json) -> Parsed<Stroke> {
    let mut fields = Fields::of(value, &["color", "width"], "a stroke")?;
    let stroke = Stroke {
        color: fields.color("color")?.ok_or("a stroke needs `color`")?,
        width: fields.number("width")?.ok_or("a stroke needs `width`")?,
    };
    fields.finish()?;
    match stroke.width > 0.0 {
        true => Ok(stroke),
        false => Err("a stroke needs a positive `width`".to_owned()),
    }
}

fn text_look(fields: &mut Fields) -> Parsed<TextLook> {
    Ok(TextLook {
        text: fields.text("text")?,
        font: fields.name("font")?,
        size: fields.number("size")?,
        weight: fields
            .whole("weight")?
            .map(|weight| {
                u16::try_from(weight).map_err(|_| format!("weight {weight} is too heavy"))
            })
            .transpose()?,
        italic: fields.flag("italic")?,
        color: fields.color("color")?,
        align: fields.pick("align", &ALIGNS)?,
        wrap: fields.read("wrap", |value| {
            value
                .as_u64()
                .and_then(|width| u32::try_from(width).ok())
                .map(|width| (width > 0).then_some(width))
                .ok_or_else(|| format!("{value} is no width in px, or 0 for none"))
        })?,
        letter_spacing: fields.number("letter_spacing")?,
        line_spacing: fields.number("line_spacing")?,
        outlines: fields
            .array("outlines")?
            .map(|outlines| outlines.into_iter().map(stroke).collect::<Parsed<Vec<_>>>())
            .transpose()?,
        shadow: fields.read("shadow", |value| unless_none(value, shadow))?,
        band: fields.read("band", |value| unless_none(value, band))?,
    })
}

fn unless_none<T>(value: &Json, read: fn(Json) -> Parsed<T>) -> Parsed<Option<T>> {
    match value.as_str() {
        Some("none") => Ok(None),
        _ => read(value.clone()).map(Some),
    }
}

fn shadow(value: Json) -> Parsed<ShadowLook> {
    let mut fields = Fields::of(value, &["color", "offset", "blur"], "a shadow")?;
    let shadow = ShadowLook {
        color: fields.color("color")?.ok_or("a shadow needs `color`")?,
        offset: fields.point("offset")?.unwrap_or_default(),
        blur: fields.number("blur")?.unwrap_or(0.0).max(0.0),
    };
    fields.finish()?;
    Ok(shadow)
}

fn band(value: Json) -> Parsed<BandLook> {
    let mut fields = Fields::of(value, &["color", "padding", "radius"], "a band")?;
    let band = BandLook {
        color: fields.color("color")?.ok_or("a band needs `color`")?,
        padding: fields.number("padding")?.unwrap_or(0.0).max(0.0),
        radius: fields.number("radius")?.unwrap_or(0.0).max(0.0),
    };
    fields.finish()?;
    Ok(band)
}

fn shape_look(fields: &mut Fields, with_kind: bool) -> Parsed<ShapeLook> {
    Ok(ShapeLook {
        shape: match with_kind {
            true => fields.pick("shape", &SHAPES)?,
            false => None,
        },
        width: fields.number("width")?,
        height: fields.number("height")?,
        corner: fields.number("corner")?,
        sides: fields
            .whole("sides")?
            .map(|sides| u32::try_from(sides).map_err(|_| "too many sides".to_owned()))
            .transpose()?,
        points: fields
            .whole("points")?
            .map(|points| u32::try_from(points).map_err(|_| "too many points".to_owned()))
            .transpose()?,
        fill: fields.optional_color("fill")?,
        stroke: fields.read("stroke", |value| unless_none(value, stroke))?,
    })
}

fn region_look(fields: &mut Fields, sized: Option<&ShapeLook>) -> Parsed<RegionLook> {
    let area = fields.text("area")?;
    let (whole, kind) = match area.as_deref() {
        None => (None, None),
        Some("whole") => (Some(true), None),
        Some(shape) => (Some(false), Some(SHAPES.find(shape)?)),
    };
    let shape = match sized {
        Some(sized) => ShapeLook {
            shape: kind,
            width: sized.width,
            height: sized.height,
            corner: sized.corner,
            ..ShapeLook::default()
        },
        None => ShapeLook {
            shape: kind,
            width: fields.number("width")?,
            height: fields.number("height")?,
            corner: fields.number("corner")?,
            ..ShapeLook::default()
        },
    };
    Ok(RegionLook {
        whole,
        shape,
        feather: fields.number("feather")?,
        invert: fields.flag("invert")?,
    })
}

fn camera_look(fields: &mut Fields, zoom: bool) -> Parsed<CameraLook> {
    Ok(CameraLook {
        interest: fields.point("interest")?,
        dolly: fields.number("dolly")?,
        zoom: match zoom {
            true => percent(fields, "zoom")?,
            false => None,
        },
        roll: fields.number("roll")?,
        pan: fields.number("pan")?,
        tilt: fields.number("tilt")?,
        angle: fields.number("angle")?,
    })
}

fn items(kind: &str, fields: &mut Fields) -> Parsed<Vec<Change>> {
    if kind == "set" {
        return restyled(fields);
    }
    let step = match kind {
        "text" => ItemStep::Text {
            timing: timing(fields)?,
            look: text_look(fields)?,
            place: place(fields)?,
        },
        "shape" => ItemStep::Shape {
            timing: timing(fields)?,
            look: shape_look(fields, true)?,
            place: place(fields)?,
        },
        "line" => ItemStep::Line {
            timing: timing(fields)?,
            from: fields.point("from")?.ok_or("give `from`")?,
            to: fields.point("to")?.ok_or("give `to`")?,
            stroke: Stroke {
                color: fields.color("color")?.unwrap_or(rikka_types::Color::WHITE),
                width: fields.number("width")?.unwrap_or(6.0).max(0.5),
            },
            arrow: fields.flag("arrow")?.unwrap_or(false),
        },
        "range" => ItemStep::Range {
            timing: timing(fields)?,
            look: region_look(fields, None)?,
            effect: match fields.text("effect")? {
                None => None,
                Some(name) => Some(rikka_assist_effects::named(
                    &name,
                    fields.object("params")?.unwrap_or_default(),
                )?),
            },
            place: place(fields)?,
        },
        "camera" => ItemStep::Camera {
            timing: timing(fields)?,
            look: camera_look(fields, true)?,
        },
        _ => ItemStep::Captions {
            captions: captions(fields)?,
            layer: fields.layer("layer")?,
            look: text_look(fields)?,
            place: place(fields)?,
        },
    };
    Ok(vec![Change::Item(Box::new(step))])
}

fn restyled(fields: &mut Fields) -> Parsed<Vec<Change>> {
    let clips = fields.needed_clips()?;
    let text = text_look(fields)?;
    let shape = shape_look(fields, true)?;
    let region = region_look(fields, Some(&shape))?;
    let place = place(fields)?;
    let footage = FootageLook {
        radius: fields.number("radius")?,
        flip_horizontal: fields.flag("flip_horizontal")?,
        flip_vertical: fields.flag("flip_vertical")?,
    };
    let camera = camera_look(fields, false)?;
    Ok(each(clips, |clip| {
        Change::Item(Box::new(ItemStep::Set {
            clip,
            place: place.clone(),
            text: text.clone(),
            shape: shape.clone(),
            footage: footage.clone(),
            region: region.clone(),
            camera: camera.clone(),
        }))
    }))
}

fn captions(fields: &mut Fields) -> Parsed<Vec<Caption>> {
    match (fields.array("lines")?, fields.path("file")?) {
        (Some(lines), None) => lines
            .into_iter()
            .enumerate()
            .map(|(index, line)| {
                caption(line).map_err(|reason| format!("line {}: {reason}", index + 1))
            })
            .collect(),
        (None, Some(file)) => subtitles::read(&file),
        _ => Err("give `lines` or a `file`, one of them".to_owned()),
    }
}

fn caption(value: Json) -> Parsed<Caption> {
    let mut fields = Fields::of(value, &["text", "from", "to"], "a caption line")?;
    let caption = Caption {
        text: fields.needed_text("text")?,
        from: fields.needed_read("from", Time::parse)?,
        to: fields.needed_read("to", Time::parse)?,
    };
    fields.finish()?;
    Ok(caption)
}

fn slot(fields: &mut Fields, name: &str) -> Parsed<usize> {
    match fields.whole(name)? {
        Some(slot) if slot >= 1 => Ok(slot as usize - 1),
        Some(_) => Err(format!("`{name}` counts from 1")),
        None => Err(format!("give `{name}`, counting from 1")),
    }
}

fn effect(kind: &str, fields: &mut Fields) -> Parsed<EffectStep> {
    Ok(match kind {
        "add" => EffectStep::Add {
            clips: fields.needed_clips()?,
            effect: rikka_assist_effects::named(
                &fields.needed_text("effect")?,
                fields.object("params")?.unwrap_or_default(),
            )?,
        },
        "set" => {
            let clip = fields.needed_clip("clip")?;
            let slot = slot(fields, "slot")?;
            let params = fields.object("params")?.ok_or("give `params`")?;
            let retune = match params.contains_key(rikka_assist_effects::TABLE) {
                true => Retune::Lookup(rikka_assist_effects::effect(Kind::ColorLookup, params)?),
                false => Retune::Settings(params),
            };
            EffectStep::Set { clip, slot, retune }
        }
        "remove" => EffectStep::Remove {
            clip: fields.needed_clip("clip")?,
            slot: slot(fields, "slot")?,
        },
        "move" => EffectStep::Move {
            clip: fields.needed_clip("clip")?,
            slot: slot(fields, "slot")?,
            to: slot(fields, "to")?,
        },
        "enable" => EffectStep::Enable {
            clip: fields.needed_clip("clip")?,
            slot: slot(fields, "slot")?,
            on: fields.flag("on")?.ok_or("give `on`")?,
        },
        _ => EffectStep::Clear {
            clips: fields.needed_clips()?,
        },
    })
}

fn key(value: Json) -> Parsed<KeyOrder> {
    let mut fields = Fields::of(value, &["at", "value", "ease"], "a key")?;
    let key = KeyOrder {
        at: fields.needed_read("at", Time::parse)?,
        value: fields.read("value", |value| match value {
            Json::Number(number) => Ok(KeyValue::Number(
                number.as_f64().ok_or("it is no finite number")? as f32,
            )),
            Json::Array(_) => point(value).map(KeyValue::Point),
            _ => color(value).map(KeyValue::Color),
        })?,
        ease: fields.pick("ease", &INTERPOLATIONS)?,
    };
    fields.finish()?;
    Ok(key)
}

fn animate(kind: &str, fields: &mut Fields) -> Parsed<Vec<Change>> {
    if kind == "preset" {
        return preset(fields);
    }
    if kind == "tween" {
        let on = fields.flag("on")?;
        let ease = fields.pick("ease", &EASINGS)?;
        let reverse = fields.flag("reverse")?.unwrap_or(false);
        return Ok(each(fields.needed_clips()?, |clip| {
            Change::Animate(AnimateStep::Tween {
                clip,
                on,
                ease,
                reverse,
            })
        }));
    }
    let step = match kind {
        "key" => AnimateStep::Key {
            clip: fields.needed_clip("clip")?,
            property: fields.needed_text("property")?,
            keys: fields
                .array("keys")?
                .ok_or("give `keys`")?
                .into_iter()
                .enumerate()
                .map(|(index, value)| {
                    key(value).map_err(|reason| format!("key {}: {reason}", index + 1))
                })
                .collect::<Parsed<Vec<_>>>()?,
        },
        _ => AnimateStep::Unkey {
            clip: fields.needed_clip("clip")?,
            property: fields.needed_text("property")?,
            at: fields.time("at")?,
        },
    };
    Ok(vec![Change::Animate(step)])
}

fn preset(fields: &mut Fields) -> Parsed<Vec<Change>> {
    let clips = fields.needed_clips()?;
    let way = match fields.needed_text("way")?.as_str() {
        "in" => Way::In,
        "out" => Way::Out,
        "loop" => Way::Loop,
        other => return Err(format!("\"{other}\" is no way; use `in`, `out` or `loop`")),
    };
    let kind = fields.needed_text("kind")?;
    let choice = match (way, kind.as_str()) {
        (_, "none") => PresetChoice::None,
        (Way::Loop, kind) => PresetChoice::Repeat(LOOPS.find(kind)?),
        (Way::In | Way::Out, kind) => PresetChoice::Enter(ANIMATIONS.find(kind)?),
    };
    let length = fields.length("length")?;
    let ease = fields.pick("ease", &EASINGS)?;
    let strength = percent(fields, "strength")?;
    let direction = fields.pick("direction", &DIRECTIONS)?;
    let letters = fields.read("letters", |value| match value {
        Json::Bool(false) => Ok(None),
        Json::Bool(true) => Ok(Some(video_editor_project::Letters::DELAY)),
        value => value
            .as_f64()
            .filter(|delay| *delay >= 0.0)
            .map(|delay| Some(delay as f32))
            .ok_or_else(|| format!("takes true, false or a delay in frames, not {value}")),
    })?;
    Ok(each(clips, |clip| {
        Change::Animate(AnimateStep::Preset {
            clip,
            way,
            choice,
            length: length.clone(),
            ease,
            strength,
            direction,
            letters,
        })
    }))
}

fn transition(kind: &str, fields: &mut Fields) -> Parsed<Vec<Change>> {
    let clips = fields.needed_clips()?;
    let edge = fields.needed_pick("edge", &EDGES)?;
    if kind == "remove" {
        return Ok(each(clips, |clip| {
            Change::Transition(TransitionStep::Remove { clip, edge })
        }));
    }
    let kind = fields.needed_pick("kind", &TRANSITIONS)?;
    let length = fields.length("length")?;
    let align = fields.pick("align", &ALIGNMENTS)?;
    let direction = fields.pick("direction", &DIRECTIONS)?;
    let ease = fields.pick("ease", &EASINGS)?;
    let tuning = TransitionTuning {
        amount: fields.number("amount")?,
        softness: fields.number("softness")?,
        blur: fields.number("blur")?,
        size: fields.number("size")?,
        shutter: fields.number("shutter")?,
        tint: fields.color("tint")?,
    };
    let sound = fields.flag("sound")?;
    Ok(each(clips, |clip| {
        Change::Transition(TransitionStep::Set {
            clip,
            edge,
            kind,
            length: length.clone(),
            align,
            direction,
            ease,
            tuning: tuning.clone(),
            sound,
        })
    }))
}

fn sound(kind: &str, fields: &mut Fields) -> Parsed<SoundStep> {
    Ok(match kind {
        "level" => SoundStep::Level {
            targets: fields.targets()?,
            volume: percent(fields, "volume")?,
            pan: percent(fields, "pan")?,
            mute: fields.flag("mute")?,
            fade_in: fields.length("fade_in")?,
            fade_out: fields.length("fade_out")?,
            shape: fields.pick("shape", &FADE_SHAPES)?,
        },
        "normalize" => SoundStep::Normalize {
            clips: fields.needed_clips()?,
            lufs: fields.number("lufs")?.unwrap_or(DEFAULT_LUFS),
        },
        _ => SoundStep::Duck {
            clips: fields.needed_clips()?,
            under: match (fields.clips("under")?, fields.array("under_layers")?) {
                (Some(clips), None) => Ducking::Clips(clips),
                (None, Some(layers)) => Ducking::Layers(
                    layers
                        .iter()
                        .map(|layer| {
                            layer
                                .as_u64()
                                .map(|layer| layer as usize)
                                .ok_or_else(|| format!("{layer} is no layer number"))
                        })
                        .collect::<Parsed<Vec<_>>>()?,
                ),
                _ => return Err("give `under` clips or `under_layers`, one of them".to_owned()),
            },
            by: fields.number("by")?.unwrap_or(DEFAULT_DUCK),
            ramp: fields
                .length("ramp")?
                .unwrap_or(Length::Seconds(DEFAULT_RAMP)),
        },
    })
}

fn marker_look(fields: &mut Fields) -> Parsed<MarkerLook> {
    Ok(MarkerLook {
        length: fields.length("length")?,
        name: fields.text("name")?,
        note: fields.text("note")?,
        color: fields.pick("color", &MARKER_COLORS)?,
    })
}

fn marker(kind: &str, fields: &mut Fields) -> Parsed<MarkerStep> {
    Ok(match kind {
        "add" => MarkerStep::Add {
            clip: fields.clip("clip")?,
            at: fields.time("at")?.unwrap_or(Time::Playhead),
            look: marker_look(fields)?,
        },
        "set" => MarkerStep::Set {
            clip: fields.clip("clip")?,
            marker: fields.whole("marker")?.ok_or("give `marker`")?,
            at: fields.time("at")?,
            look: marker_look(fields)?,
        },
        "remove" => MarkerStep::Remove {
            clip: fields.clip("clip")?,
            marker: fields.whole("marker")?.ok_or("give `marker`")?,
        },
        _ => MarkerStep::Clear {
            clip: fields.clip("clip")?,
        },
    })
}
