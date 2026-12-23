use std::path::PathBuf;

use animator_fluid::{Aim, EmitterSetting, Preset as LiquidPreset};
use animator_prop::PropSetting;
use animator_refine::{Dial, Preset as RefinePreset};
use animator_screen::Fit;
use rikka_assist_steps::{Fields, Parsed, change_name, steps, triple, unknown};
use rikka_mmd::VmdCurve;
use rikka_model_core::PartSlot;
use rikka_model_core::glam::Vec3;
use serde_json::{Map, Value as Json, json};

use crate::request::{
    BoneChange, BoneKey, BoneRef, Change, EditRequest, HoldChange, HolderRef, ItemStep,
    LiquidChange, LiquidShape, LiquidStep, OutfitChange, ParentChange, ParentTo, RefineChange,
    Resting, ScreenChange, ScreenShown, SpotChange, Step, TakeOffChange, ToolRequest,
};
use crate::steps::STEPS;
use crate::vocabulary::side_named;
use crate::{cloth, look, parse, sound, wind};

pub(crate) const FITS: [(&str, Fit); 3] = [
    ("fill", Fit::Fill),
    ("fit", Fit::Fit),
    ("stretch", Fit::Stretch),
];

const OWN: &str = "own";
const GROUND: &str = "ground";
const WORLD: &str = "world";
const NONE: &str = "none";
const SCENE: &str = "scene";

type Reader = fn(Json) -> Result<Change, crate::argument_error::ArgumentError>;

pub(crate) fn edit(input: Json) -> Parsed<ToolRequest> {
    let mut fields = Fields::of(input, &["name", "steps", "view"], "Edit")?;
    let request = EditRequest {
        name: change_name(&fields.needed_text("name")?)?,
        steps: steps(fields.needed_value("steps")?, STEPS, step)?,
        view: fields
            .read("view", |value| {
                let shown = match value {
                    Json::Bool(false) => return Ok(None),
                    Json::Bool(true) => json!({}),
                    view => view.clone(),
                };
                parse::render(shown)
                    .map(Some)
                    .map_err(|error| error.to_string())
            })?
            .flatten(),
    };
    fields.finish()?;
    Ok(ToolRequest::Edit(request))
}

fn refine(fields: &mut Fields) -> Parsed<Change> {
    let presets = RefinePreset::ALL.map(|preset| (preset.name(), preset));
    let mut recipe = fields
        .choice("preset", &presets)?
        .unwrap_or_default()
        .recipe();
    if let Some(fits) = fields.flag("fits")? {
        recipe = recipe.fitting(fits);
    }
    let strengths = fields.read("strengths", |value| {
        value
            .as_object()
            .ok_or_else(|| format!("takes strengths by name, not {value}"))?
            .iter()
            .map(|(name, value)| strength(name, value))
            .collect::<Parsed<Vec<(Dial, f32)>>>()
    })?;
    for (dial, strength) in strengths.into_iter().flatten() {
        recipe.set(dial, strength);
    }
    Ok(Change::Refine(RefineChange {
        figure: fields.needed_text("figure")?,
        recipe,
    }))
}

fn strength(name: &str, value: &Json) -> Parsed<(Dial, f32)> {
    let dial = Dial::ALL
        .into_iter()
        .find(|dial| dial.name() == name)
        .ok_or_else(|| unknown("strength", name, Dial::ALL.into_iter().map(Dial::name)))?;
    let range = dial.range();
    let strength = value
        .as_f64()
        .map(|strength| strength as f32)
        .filter(|strength| range.contains(strength))
        .ok_or_else(|| {
            format!(
                "{name} takes a number from {} to {}, not {value}",
                range.start(),
                range.end()
            )
        })?;
    Ok((dial, strength))
}

fn step(fields: &mut Fields) -> Parsed<Step> {
    let op = STEPS
        .iter()
        .map(rikka_assist_steps::Op::name)
        .find(|op| *op == fields.what())
        .unwrap_or_default();
    let (family, kind) = op.split_once('.').unwrap_or((op, ""));
    let change = match (family, kind) {
        ("figure", "pose") => through(fields, parse::pose)?,
        ("figure", "cloth") => through(fields, cloth::set_cloth)?,
        ("figure", _) => figure(op, fields)?,
        ("bones", "key") => Change::Bones(BoneChange {
            subject: fields.needed_text("subject")?,
            keys: listed(fields, "keys", bone_key)?,
        }),
        ("motion", "refine") => refine(fields)?,
        ("motion", "clear") => Change::Clear {
            subject: fields.needed_text("subject")?,
        },
        ("camera", "key") => through(fields, parse::camera)?,
        ("camera", "follow") => Change::Follow {
            bone: fields.needed_read("bone", bone_or_none)?,
            frame: fields.count("frame")?,
        },
        ("camera", "cut") => Change::Cut {
            camera: fields.name("camera")?.filter(|camera| camera != SCENE),
            frame: fields.count("frame")?,
        },
        ("keys", "copy") => through(fields, parse::copy_keys)?,
        ("keys", action) => {
            let mut given = fields.rest();
            given.insert("action".to_owned(), Json::from(action));
            parse::keys(Json::Object(given)).map_err(|error| error.to_string())?
        }
        ("look", "graph") => through(fields, look::edit_graph)?,
        ("look", "materials") => through(fields, look::materials)?,
        ("look", "key") => through(fields, look::look_keys)?,
        ("look", "reset") => through(fields, look::look_reset)?,
        ("wind", "set") => through(fields, wind::set_wind)?,
        ("sound", "rendering") => through(fields, sound::set_sound)?,
        ("sound", op) => {
            let mut given = fields.rest();
            given.insert("op".to_owned(), Json::from(op));
            sound::set_sound(json!({ "edits": [given] })).map_err(|error| match error {
                crate::argument_error::ArgumentError::AtEdit { source, .. } => source.to_string(),
                error => error.to_string(),
            })?
        }
        ("item", _) => Change::Item(item(op, fields)?),
        ("liquid", _) => Change::Liquid(liquid(op, fields)?),
        ("output", "size") => Change::Output {
            width: fields.needed_count("width")?,
            height: fields.needed_count("height")?,
        },
        _ => return Err(unread(op)),
    };
    Ok(Step { op, change })
}

fn through(fields: &mut Fields, read: Reader) -> Parsed<Change> {
    read(Json::Object(fields.rest())).map_err(|error| error.to_string())
}

fn three(value: &Json) -> Parsed<Vec3> {
    triple(value).map(Vec3::from_array)
}

fn curve(fields: &mut Fields) -> Parsed<Option<VmdCurve>> {
    fields.read("curve", |value| {
        parse::curve(value).map_err(|error| error.to_string())
    })
}

fn listed<T>(fields: &mut Fields, name: &str, read: impl Fn(&Json) -> Parsed<T>) -> Parsed<Vec<T>> {
    match fields.array(name)? {
        Some(values) if !values.is_empty() => values
            .iter()
            .enumerate()
            .map(|(index, value)| {
                read(value).map_err(|reason| format!("`{name}` {}: {reason}", index + 1))
            })
            .collect(),
        _ => Err(format!("`{name}` is empty")),
    }
}

fn bone(value: &Json) -> Parsed<BoneRef> {
    let mut fields = Fields::of(value.clone(), &["figure", "bone"], "a bone")?;
    Ok(BoneRef {
        figure: fields.needed_text("figure")?,
        bone: fields.needed_text("bone")?,
    })
}

fn bone_or_none(value: &Json) -> Parsed<Option<BoneRef>> {
    match value.as_str() {
        Some(NONE) => Ok(None),
        _ => bone(value).map(Some),
    }
}

fn hand(value: &Json) -> Parsed<animator_body::Side> {
    side_named(value.as_str().unwrap_or_default())
        .ok_or_else(|| format!("{value} is no hand; use `left` or `right`"))
}

fn unread(op: &str) -> String {
    format!("`{op}` is not understood")
}

fn figure(op: &str, fields: &mut Fields) -> Parsed<Change> {
    Ok(match op {
        "figure.outfit" => {
            let (parts, materials) = garments(fields)?;
            Change::Outfit(OutfitChange {
                wearer: fields.needed_text("subject")?,
                parts,
                materials,
                shown: fields.flag("shown")?.ok_or("figure.outfit needs `shown`")?,
                frame: fields.count("frame")?,
            })
        }
        "figure.take_off" => {
            let (parts, materials) = garments(fields)?;
            let on = fields.name("on")?;
            Change::TakeOff(TakeOffChange {
                figure: fields.needed_text("figure")?,
                parts,
                materials,
                how: match (fields.needed_text("how")?.as_str(), on) {
                    ("hang", Some(on)) => Resting::Hang { on },
                    ("hang", None) => return Err("`hang` needs the item it hangs `on`".to_owned()),
                    ("lay", on) => Resting::Lay { on },
                    ("drop", None) => Resting::Drop,
                    ("drop", Some(_)) => {
                        return Err("`drop` falls freely; leave out `on`".to_owned());
                    }
                    (other, _) => {
                        return Err(unknown("way to rest", other, ["hang", "lay", "drop"]));
                    }
                },
                copy: fields.flag("copy")?.unwrap_or_default(),
                name: fields.name("name")?,
                frame: fields.count("frame")?,
            })
        }
        "figure.parent" => Change::Parent(ParentChange {
            figure: fields.needed_text("figure")?,
            bone: fields.name("bone")?,
            to: fields.needed_read("to", |value| match value.as_str() {
                Some(OWN) => Ok(ParentTo::Own),
                Some(GROUND) => Ok(ParentTo::Ground),
                _ => bone(value).map(ParentTo::Bone),
            })?,
            frame: fields.count("frame")?,
        }),
        "figure.hold" => Change::Hold(HoldChange {
            figure: fields.needed_text("figure")?,
            hand: fields.needed_read("hand", hand)?,
            garment: fields.needed_text("garment")?,
            worn_by: fields.name("worn_by")?,
            at: fields.needed_read("at", |value| {
                let at = three(value)?;
                match at.cmpge(Vec3::ZERO).all() && at.cmple(Vec3::ONE).all() {
                    true => Ok(at),
                    false => Err(format!("{value} lies outside 0 to 1")),
                }
            })?,
            reach: fields.number_in("reach", 0.005..=0.5, " m")?,
            from: fields.count("from")?,
            until: fields.count("until")?,
            ease: fields.count("ease")?,
        }),
        "figure.release" => Change::Release {
            figure: fields.needed_text("figure")?,
            hand: fields.needed_read("hand", hand)?,
            frame: fields.count("frame")?,
        },
        _ => return Err(unread(op)),
    })
}

fn garments(fields: &mut Fields) -> Parsed<(Vec<PartSlot>, Vec<String>)> {
    let parts: Vec<PartSlot> = fields
        .take::<Vec<String>>("parts")?
        .unwrap_or_default()
        .iter()
        .map(|part| slot(part))
        .collect::<Parsed<_>>()?;
    let materials: Vec<String> = fields.take("materials")?.unwrap_or_default();
    match parts.is_empty() && materials.is_empty() {
        true => Err("give `parts`, `materials` or both".to_owned()),
        false => Ok((parts, materials)),
    }
}

fn slot(name: &str) -> Parsed<PartSlot> {
    PartSlot::ALL
        .into_iter()
        .find(|slot| slot.id() == name)
        .ok_or_else(|| unknown("part", name, PartSlot::ALL.map(PartSlot::id)))
}

fn bone_key(value: &Json) -> Parsed<BoneKey> {
    let mut fields = Fields::of(
        value.clone(),
        &["frame", "bone", "move", "turn", "curve"],
        "a bone key",
    )?;
    let key = BoneKey {
        frame: fields.count("frame")?.ok_or("a bone key needs `frame`")?,
        bone: fields.needed_text("bone")?,
        offset: fields.read("move", three)?,
        turn: fields.read("turn", three)?,
        curve: curve(&mut fields)?,
    };
    match key.offset.is_none() && key.turn.is_none() {
        true => Err("give `move`, `turn` or both".to_owned()),
        false => Ok(key),
    }
}

fn levels(fields: &mut Fields) -> Parsed<Vec<(PropSetting, f32)>> {
    let mut levels = Vec::new();
    let mut set = |setting: PropSetting, value: f32| match setting.fits(value) {
        true => {
            levels.push((setting, value));
            Ok(())
        }
        false => {
            let range = setting.range();
            Err(format!(
                "`{}`: {value} is outside {} to {}",
                setting.id(),
                range.start(),
                range.end()
            ))
        }
    };
    if let Some(at) = fields.read("position", three)? {
        set(PropSetting::X, at.x)?;
        set(PropSetting::Y, at.y)?;
        set(PropSetting::Z, at.z)?;
    }
    if let Some(turned) = fields.read("rotation", three)? {
        set(PropSetting::Pitch, turned.x)?;
        set(PropSetting::Yaw, turned.y)?;
        set(PropSetting::Roll, turned.z)?;
    }
    if let Some(scale) = fields.number("scale")? {
        set(PropSetting::Scale, scale)?;
    }
    if let Some(visible) = fields.flag("visible")? {
        set(PropSetting::Visible, f32::from(u8::from(visible)))?;
    }
    if let Some(fov) = fields.number("fov")? {
        set(PropSetting::Fov, fov)?;
    }
    Ok(levels)
}

fn item(op: &str, fields: &mut Fields) -> Parsed<ItemStep> {
    if op == "item.add_camera" {
        return Ok(ItemStep::AddCamera {
            name: fields.name("name")?.ok_or("item.add_camera needs `name`")?,
            levels: levels(fields)?,
        });
    }
    if op == "item.add_board" {
        return Ok(ItemStep::AddBoard {
            name: fields.name("name")?.ok_or("item.add_board needs `name`")?,
            width: fields.number_in("width", 0.01..=100.0, " m")?,
            height: fields.number_in("height", 0.01..=100.0, " m")?,
            levels: levels(fields)?,
        });
    }
    let item = fields.needed_text("item")?;
    Ok(match op {
        "item.set" => ItemStep::Set {
            item,
            name: fields.name("name")?,
            width: fields.number_in("width", 0.01..=100.0, " m")?,
            height: fields.number_in("height", 0.01..=100.0, " m")?,
            levels: levels(fields)?,
            frame: fields.count("frame")?,
            curve: curve(fields)?,
        },
        "item.attach" => ItemStep::Attach {
            item,
            to: fields.needed_read("to", holder)?,
            frame: fields.count("frame")?,
        },
        "item.screen" => ItemStep::Screen {
            item,
            change: screen(fields)?,
        },
        "item.remove" => ItemStep::Remove { item },
        _ => return Err(unread(op)),
    })
}

fn holder(value: &Json) -> Parsed<HolderRef> {
    if value.as_str() == Some(WORLD) {
        return Ok(HolderRef::World);
    }
    let mut fields = Fields::of(
        value.clone(),
        &["figure", "bone", "hand", "item"],
        "a holder",
    )?;
    let (figure, bone, item) = (
        fields.name("figure")?,
        fields.name("bone")?,
        fields.name("item")?,
    );
    let hand = fields.read("hand", hand)?;
    match (figure, bone, hand, item) {
        (Some(figure), Some(bone), None, None) => Ok(HolderRef::Bone(BoneRef { figure, bone })),
        (Some(figure), None, Some(side), None) => Ok(HolderRef::Hand { figure, side }),
        (None, bone, None, Some(item)) => Ok(HolderRef::Item { item, bone }),
        _ => Err("give a figure with a `bone` or `hand`, an `item`, or \"world\"".to_owned()),
    }
}

fn file(fields: &mut Fields, name: &str) -> Parsed<Option<PathBuf>> {
    match fields.path(name)? {
        Some(path) if !path.is_file() => {
            Err(format!("`{name}`: there is no file at {}", path.display()))
        }
        path => Ok(path),
    }
}

fn screen(fields: &mut Fields) -> Parsed<ScreenChange> {
    let shown = [
        fields.name("camera")?.map(ScreenShown::Camera),
        file(fields, "video")?.map(ScreenShown::Video),
        file(fields, "picture")?.map(ScreenShown::Picture),
        fields
            .flag("mirror")?
            .filter(|on| *on)
            .map(|_| ScreenShown::Mirror),
        fields
            .flag("off")?
            .filter(|on| *on)
            .map(|_| ScreenShown::Off),
    ];
    let mut shown = shown.into_iter().flatten();
    let source = shown.next();
    if shown.next().is_some() {
        return Err("give one of `camera`, `video`, `picture`, `mirror` or `off`".to_owned());
    }
    Ok(ScreenChange {
        surface: fields.name("surface")?,
        shown: source,
        start: fields.count("start")?,
        speed: fields.number_in("speed", 0.05..=16.0, "×")?,
        looping: fields.flag("loop")?,
        fit: fields.choice("fit", &FITS)?,
        brightness: fields.number_in("brightness", 0.0..=100.0, "")?,
    })
}

fn liquid(op: &str, fields: &mut Fields) -> Parsed<LiquidStep> {
    Ok(match op {
        "liquid.add" => LiquidStep::Add {
            name: fields.name("name")?.ok_or("liquid.add needs `name`")?,
            change: Box::new(liquid_change(fields)?),
        },
        "liquid.set" => LiquidStep::Set {
            liquid: fields.needed_text("liquid")?,
            change: Box::new(liquid_change(fields)?),
        },
        "liquid.remove" => LiquidStep::Remove {
            liquid: fields.needed_text("liquid")?,
        },
        _ => return Err(unread(op)),
    })
}

fn spot(fields: &mut Fields, name: &str, on: &str) -> Parsed<SpotChange> {
    Ok(SpotChange {
        at: fields.read(name, three)?.map(|at| at.to_array()),
        on: fields.read(on, bone_or_none)?,
    })
}

fn liquid_change(fields: &mut Fields) -> Parsed<LiquidChange> {
    let figure = fields.name("figure")?;
    let shape = match (fields.text("shape")?.as_deref(), figure) {
        (Some("surface"), Some(figure)) => Some(LiquidShape::Surface { figure }),
        (Some("surface"), None) => return Err("a surface needs its `figure`".to_owned()),
        (_, Some(_)) => return Err("`figure` goes with the `surface` shape".to_owned()),
        (Some("stream"), None) => Some(LiquidShape::Stream),
        (Some("shower"), None) => Some(LiquidShape::Shower),
        (Some("drip"), None) => Some(LiquidShape::Drip),
        (Some("blob"), None) => Some(LiquidShape::Blob),
        (Some(other), None) => {
            return Err(unknown(
                "shape",
                other,
                ["stream", "shower", "drip", "blob", "surface"],
            ));
        }
        (None, None) => None,
    };
    let values: Map<String, Json> = fields.object("values")?.unwrap_or_default();
    Ok(LiquidChange {
        shape,
        aim: fields.read("aim", |value| {
            let named = value.as_str().unwrap_or_default();
            Aim::ALL
                .into_iter()
                .find(|aim| aim.id() == named)
                .ok_or_else(|| unknown("aim", named, Aim::ALL.map(Aim::id)))
        })?,
        preset: fields.read("preset", |value| {
            let named = value.as_str().unwrap_or_default();
            LiquidPreset::named(named)
                .ok_or_else(|| unknown("liquid", named, LiquidPreset::ALL.map(LiquidPreset::id)))
        })?,
        launch: spot(fields, "launch", "launch_on")?,
        target: spot(fields, "target", "target_on")?,
        size: fields.number_in("size", 0.01..=0.5, " m")?,
        start: fields.count("start")?,
        length: fields.count("length")?,
        levels: values
            .iter()
            .map(|(name, value)| {
                let setting = EmitterSetting::ALL
                    .iter()
                    .copied()
                    .find(|setting| setting.id() == name)
                    .ok_or_else(|| {
                        unknown(
                            "liquid setting",
                            name,
                            EmitterSetting::ALL.iter().map(|setting| setting.id()),
                        )
                    })?;
                let value = value
                    .as_f64()
                    .ok_or_else(|| format!("`{name}` takes a number, not {value}"))?;
                Ok((setting, value as f32))
            })
            .collect::<Parsed<_>>()?,
        frame: fields.count("frame")?,
        curve: curve(fields)?,
    })
}
