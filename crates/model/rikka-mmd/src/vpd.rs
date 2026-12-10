use std::fmt::Write as _;

use rikka_model_core::glam::{Quat, Vec3};
use rikka_model_core::{Conversion, CoordinateSystem, Error, Result};

use crate::MMD_UNIT_SCALE;

const MAGIC: &str = "Vocaloid Pose Data file";
const BOM: &str = "\u{feff}";

#[derive(Clone, Debug, PartialEq)]
pub struct VpdBone {
    pub name: String,
    pub translation: Vec3,
    pub rotation: Quat,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VpdMorph {
    pub name: String,
    pub weight: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Vpd {
    pub model: String,
    pub bones: Vec<VpdBone>,
    pub morphs: Vec<VpdMorph>,
}

fn damaged(reason: impl Into<String>) -> Error {
    Error::Damaged(format!("VPD: {}", reason.into()))
}

fn decoded(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) => text.trim_start_matches(BOM).to_owned(),
        Err(_) => encoding_rs::SHIFT_JIS.decode(bytes).0.into_owned(),
    }
}

fn uncommented(text: &str) -> String {
    let mut held = String::new();
    for line in text.lines() {
        held.push_str(line.split("//").next().unwrap_or_default());
        held.push('\n');
    }
    held
}

struct Block<'a> {
    kind: &'a str,
    name: &'a str,
    values: Vec<&'a str>,
}

fn blocks(body: &str) -> Result<(&str, Vec<Block<'_>>)> {
    let first = body.find('{').unwrap_or(body.len());
    let mut header = body[..first].split(';').map(str::trim);
    let model = header
        .next()
        .filter(|model| !model.is_empty())
        .ok_or_else(|| damaged("no model name"))?;
    let mut found = Vec::new();
    let mut rest = body;
    while let Some(open) = rest.find('{') {
        let kind = rest[..open].rsplit(';').next().unwrap_or_default().trim();
        let close = rest[open..]
            .find('}')
            .map(|at| open + at)
            .ok_or_else(|| damaged(format!("unclosed block {kind}")))?;
        let inner = &rest[open + 1..close];
        let (name, values) = inner.split_once('\n').unwrap_or((inner, ""));
        found.push(Block {
            kind: kind.trim_end_matches(|letter: char| letter.is_ascii_digit()),
            name: name.trim(),
            values: values
                .split(';')
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .collect(),
        });
        rest = &rest[close + 1..];
    }
    Ok((model, found))
}

fn numbers<const N: usize>(text: &str) -> Result<[f32; N]> {
    let parsed: Vec<f32> = text
        .split(',')
        .map(|part| part.trim().parse::<f32>())
        .collect::<std::result::Result<_, _>>()
        .map_err(|error| damaged(format!("bad number in \"{text}\": {error}")))?;
    let count = parsed.len();
    let values: [f32; N] = parsed
        .try_into()
        .map_err(|_| damaged(format!("expected {N} numbers, found {count}")))?;
    match values.iter().all(|value| value.is_finite()) {
        true => Ok(values),
        false => Err(damaged("non-finite number")),
    }
}

impl Vpd {
    pub fn read(bytes: &[u8], coordinates: CoordinateSystem, scale: f32) -> Result<Vpd> {
        let text = decoded(bytes);
        if !text.trim_start().starts_with(MAGIC) {
            return Err(damaged("not a Vocaloid Pose Data file"));
        }
        let body = uncommented(&text[text.find(MAGIC).unwrap_or(0) + MAGIC.len()..]);
        let (model, found) = blocks(&body)?;
        let mut pose = Vpd {
            model: model.trim_end_matches(".osm").to_owned(),
            ..Vpd::default()
        };
        for block in found {
            let value = |at: usize| block.values.get(at).copied().unwrap_or_default();
            match block.kind {
                "Bone" => {
                    let [x, y, z] = numbers::<3>(value(0))?;
                    let [qx, qy, qz, qw] = numbers::<4>(value(1))?;
                    let rotation = Quat::from_xyzw(qx, qy, qz, qw);
                    if rotation.length() < f32::EPSILON {
                        return Err(damaged(format!("zero rotation on {}", block.name)));
                    }
                    pose.bones.push(VpdBone {
                        name: block.name.to_owned(),
                        translation: Vec3::new(x, y, z),
                        rotation: rotation.normalize(),
                    });
                }
                "Morph" => {
                    let [weight] = numbers::<1>(value(0))?;
                    pose.morphs.push(VpdMorph {
                        name: block.name.to_owned(),
                        weight,
                    });
                }
                other => return Err(damaged(format!("unknown block \"{other}\""))),
            }
        }
        let conversion = Conversion::new(
            CoordinateSystem::LEFT_HANDED_Y_UP,
            coordinates,
            MMD_UNIT_SCALE * scale,
        );
        if !conversion.is_identity() {
            pose.convert(&conversion);
        }
        Ok(pose)
    }

    pub fn to_bytes(&self, coordinates: CoordinateSystem, scale: f32) -> Vec<u8> {
        let mut pose = self.clone();
        let conversion = Conversion::new(
            coordinates,
            CoordinateSystem::LEFT_HANDED_Y_UP,
            (MMD_UNIT_SCALE * scale).recip(),
        );
        if !conversion.is_identity() {
            pose.convert(&conversion);
        }
        let mut text = String::new();
        let _ = write!(
            text,
            "{MAGIC}\r\n\r\n{}.osm;\t\t// 親ファイル名\r\n{};\t\t\t\t// 総ポーズボーン数\r\n\r\n",
            pose.model.trim_end_matches(".osm"),
            pose.bones.len()
        );
        for (index, bone) in pose.bones.iter().enumerate() {
            let rotation = bone.rotation.normalize();
            let _ = write!(
                text,
                "Bone{index}{{{}\r\n  {:.6},{:.6},{:.6};\t\t\t\t// trans x,y,z\r\n  {:.6},{:.6},{:.6},{:.6};\t\t// Quaternion x,y,z,w\r\n}}\r\n\r\n",
                bone.name,
                bone.translation.x,
                bone.translation.y,
                bone.translation.z,
                rotation.x,
                rotation.y,
                rotation.z,
                rotation.w,
            );
        }
        for (index, morph) in pose.morphs.iter().enumerate() {
            let _ = write!(
                text,
                "Morph{index}{{{}\r\n  {:.6};\t\t\t\t// weight\r\n}}\r\n\r\n",
                morph.name, morph.weight,
            );
        }
        encoding_rs::SHIFT_JIS.encode(&text).0.into_owned()
    }

    fn convert(&mut self, conversion: &Conversion) {
        for bone in &mut self.bones {
            bone.translation = conversion.point(bone.translation);
            bone.rotation = conversion.rotation(bone.rotation);
        }
    }
}
