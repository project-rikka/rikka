use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::bench::Bench;
use crate::{Told, combine, dress, fit, look, mesh, modify, paint, rig, shape, unwrap};

pub(crate) trait Act: std::fmt::Debug + Send + Sync {
    fn run(&self, bench: &mut Bench) -> Told<()>;
}

/// One change to a model.
#[derive(Debug)]
pub struct Step {
    name: &'static str,
    act: Box<dyn Act>,
}

type Fields = Map<String, Value>;

fn read<T: DeserializeOwned + Act + 'static>(fields: Fields) -> Told<Box<dyn Act>> {
    let attempt = |fields: Fields| serde_json::from_value::<T>(Value::Object(fields));
    let error = match attempt(fields.clone()) {
        Ok(step) => return Ok(Box::new(step)),
        Err(error) => error.to_string(),
    };
    let blamed = fields.keys().find(|name| {
        let mut others = fields.clone();
        others.remove(name.as_str());
        attempt(others)
            .err()
            .is_none_or(|other| other.to_string() != error)
    });
    Err(match blamed {
        Some(name) => format!("`{name}`: {error}"),
        None => error,
    })
}

macro_rules! steps {
    ($($name:literal => $body:ty,)*) => {
        impl Step {
            /// The names of all steps.
            pub const NAMES: &'static [&'static str] = &[$($name),*];

            /// Reads a step from its fields.
            pub fn read(name: &str, fields: Fields) -> Told<Step> {
                let (name, act) = match name {
                    $($name => ($name, read::<$body>(fields)?),)*
                    _ => return Err(format!("there is no step \"{name}\"")),
                };
                Ok(Step { name, act })
            }
        }
    };
}

steps! {
    "shape.loft" => shape::Loft,
    "shape.tube" => shape::Tube,
    "shape.revolve" => shape::Revolve,
    "shape.box" => shape::Block,
    "shape.ball" => shape::Ball,
    "shape.plate" => shape::Plate,
    "shape.strands" => shape::Strands,
    "shape.mesh" => shape::Raw,
    "shape.cover" => fit::Cover,
    "shape.repeat" => combine::Repeat,
    "shape.combine" => combine::Combine,
    "mesh.move" => mesh::Move,
    "mesh.points" => mesh::Points,
    "mesh.pin" => mesh::PinTo,
    "mesh.smooth" => mesh::Smooth,
    "mesh.extrude" => mesh::Extrude,
    "mesh.inset" => mesh::Inset,
    "mesh.rim" => mesh::Rim,
    "mesh.fill" => mesh::Fill,
    "mesh.bridge" => mesh::Bridge,
    "mesh.cut" => mesh::Cut,
    "mesh.bevel" => mesh::Bevel,
    "mesh.subdivide" => mesh::Subdivide,
    "mesh.thicken" => mesh::Thicken,
    "mesh.delete" => mesh::Delete,
    "mesh.merge" => mesh::Merge,
    "mesh.simplify" => mesh::Simplify,
    "mesh.quads" => mesh::Quads,
    "mesh.symmetrize" => mesh::Symmetrize,
    "mesh.repair" => mesh::Repair,
    "mesh.shade" => mesh::Shade,
    "mesh.region" => mesh::Region,
    "mesh.material" => mesh::Assign,
    "mesh.detach" => combine::Detach,
    "mesh.join" => combine::Join,
    "modifier.set" => modify::SetModifier,
    "modifier.remove" => modify::RemoveModifier,
    "modifier.apply" => modify::ApplyModifier,
    "fit.clear" => fit::Clear,
    "fit.wrap" => fit::Wrap,
    "fit.hide" => fit::Hide,
    "rig.bone" => rig::SetBone,
    "rig.chain" => rig::Chain,
    "rig.hang" => rig::Hang,
    "rig.bind" => rig::Bind,
    "rig.weight" => rig::Weight,
    "rig.smooth" => rig::SmoothWeights,
    "rig.swing" => rig::SetSwing,
    "rig.collider" => rig::SetCollider,
    "rig.remove" => rig::Remove,
    "pose.set" => rig::SetPose,
    "pose.standard" => rig::StandardPoses,
    "expression.set" => dress::SetExpression,
    "part.set" => dress::SetPart,
    "part.copy" => dress::CopyPart,
    "part.rename" => dress::RenamePart,
    "part.remove" => dress::RemovePart,
    "outfit.set" => dress::SetOutfit,
    "outfit.remove" => dress::RemoveOutfit,
    "model.set" => dress::SetModel,
    "material.set" => look::SetMaterial,
    "material.remove" => look::RemoveMaterial,
    "image.add" => look::AddImage,
    "image.remove" => look::RemoveImage,
    "uv.unwrap" => unwrap::Unwrap,
    "uv.seam" => unwrap::Seam,
    "paint.layer" => paint::SetLayer,
    "paint.remove" => paint::RemoveLayer,
    "paint.set" => paint::SetPainting,
}

impl Step {
    #[must_use]
    pub fn name(&self) -> &'static str {
        self.name
    }

    pub(crate) fn run(&self, bench: &mut Bench) -> Told<()> {
        self.act.run(bench)
    }
}
