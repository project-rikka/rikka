use glam::{Quat, Vec3};
use rikka_rk3d::{
    Axes, Combination, Construction, Key, Lineage, Modifier, ModifierOperation, PartRef,
};
use rikka_rk3d_build::{Built, StackCache, build};
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::Told;
use crate::bench::{Bench, listed, partner_in};
use crate::step::Act;
use crate::value::words;

const NO_AXES: Axes = Axes {
    x: false,
    y: false,
    z: false,
};
const AXES: [&str; 3] = ["axes", "cut", "flipped"];
/// The kinds of modifiers there are, as steps and files name them.
pub const MODIFIERS: [&str; 13] = [
    "mirror",
    "subdivide",
    "thicken",
    "bevel",
    "repeat",
    "combine",
    "weld",
    "wrap",
    "lattice",
    "simplify",
    "triangulate",
    "sharpen-edges",
    "weight-normals",
];

/// A modifier as it does something sensible before anyone sets a value. Those that need another
/// part take `part`.
fn usual(kind: &str, part: &PartRef) -> Option<ModifierOperation> {
    Some(match kind {
        "mirror" => ModifierOperation::Mirror {
            axes: Axes { x: true, ..NO_AXES },
            cut: NO_AXES,
            flipped: NO_AXES,
            merge: Some(0.0005),
        },
        "subdivide" => ModifierOperation::Subdivide {
            levels: 1,
            smooth: true,
        },
        "thicken" => ModifierOperation::Thicken {
            thickness: 0.003,
            offset: -1.0,
            even: true,
            rim: true,
        },
        "bevel" => ModifierOperation::Bevel {
            width: 0.002,
            segments: 2,
            profile: 0.5,
            angle: Some(30.0),
            harden: false,
        },
        "repeat" => ModifierOperation::Repeat {
            count: 2,
            offset: Vec3::X,
            relative: true,
            merge: None,
        },
        "combine" => ModifierOperation::Combine {
            part: part.clone(),
            how: Combination::Difference,
        },
        "weld" => ModifierOperation::Weld { distance: 0.0001 },
        "wrap" => ModifierOperation::Wrap {
            part: part.clone(),
            offset: 0.002,
            outside_only: false,
        },
        "lattice" => ModifierOperation::Lattice {
            center: Vec3::ZERO,
            turn: Quat::IDENTITY,
            size: Vec3::ONE,
            resolution: [2; 3],
            points: (0..8)
                .map(|index| {
                    let side = |bit: usize| if index & bit == 0 { -0.5 } else { 0.5 };
                    Vec3::new(side(1), side(2), side(4))
                })
                .collect(),
        },
        "simplify" => ModifierOperation::Simplify {
            share: 0.5,
            symmetric: false,
        },
        "triangulate" => ModifierOperation::Triangulate,
        "sharpen-edges" => ModifierOperation::SharpenEdges { angle: 30.0 },
        "weight-normals" => ModifierOperation::WeightNormals { keep_sharp: true },
        _ => return None,
    })
}

fn axes_named(text: &str) -> Value {
    let has = |axis: char| text.contains(axis);
    serde_json::json!({ "x": has('x'), "y": has('y'), "z": has('z') })
}

/// `known`, or the usual form of the wanted kind, with the given values set.
fn with_values(
    known: Option<&ModifierOperation>,
    wanted: &Map<String, Value>,
    place: &PartRef,
) -> Told<ModifierOperation> {
    let kind_of = |fields: &Map<String, Value>| {
        let kind = fields.get("kind").and_then(Value::as_str);
        kind.map(str::to_owned)
    };
    let fields = |operation: &ModifierOperation| match serde_json::to_value(operation) {
        Ok(Value::Object(fields)) => Ok(fields),
        Ok(_) => Err("the modifier has no values".to_owned()),
        Err(error) => Err(words(error)),
    };
    let known = known.map(fields).transpose()?;
    let kind = kind_of(wanted).or_else(|| known.as_ref().and_then(kind_of));
    let kind = kind.ok_or_else(|| format!("`does` needs a `kind`: {}", MODIFIERS.join(", ")))?;
    let mut merged = match known.filter(|known| kind_of(known).as_ref() == Some(&kind)) {
        Some(known) => known,
        None => {
            let usual = usual(&kind, place).ok_or_else(|| {
                format!(
                    "there is no modifier \"{kind}\"; use {}",
                    MODIFIERS.join(", ")
                )
            })?;
            if usual.part().is_some() && !wanted.contains_key("part") {
                return Err(format!("{kind} needs `part`, the other part"));
            }
            fields(&usual)?
        }
    };
    for (name, value) in wanted {
        let value = match value {
            Value::String(text) if AXES.contains(&name.as_str()) => axes_named(text),
            value => value.clone(),
        };
        merged.insert(name.clone(), value);
    }
    serde_json::from_value(Value::Object(merged)).map_err(|error| format!("`does`: {error}"))
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct SetModifier {
    part: PartRef,
    modifier: Key,
    does: Option<Map<String, Value>>,
    name: Option<String>,
    enabled: Option<bool>,
    order: Option<usize>,
}

impl Act for SetModifier {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        bench.part(&self.part)?;
        let Some(part) = bench.document.part_mut(&self.part) else {
            return Ok(());
        };
        let known = part.construction.as_ref().and_then(|held| {
            let mut modifiers = held.modifiers.iter();
            modifiers.position(|modifier| modifier.key == self.modifier)
        });
        if part.construction.is_none() {
            let lineage = Lineage::random().map_err(words)?;
            let shown = part.mesh.separated(lineage);
            part.construction = Some(Construction {
                cage: std::mem::replace(&mut part.mesh, shown),
                modifiers: Vec::new(),
                built: None,
            });
        }
        let Some(construction) = &mut part.construction else {
            return Ok(());
        };
        let modifiers = &mut construction.modifiers;
        let nothing = Map::new();
        let wanted = self.does.as_ref().unwrap_or(&nothing);
        let before = known.map(|at| &modifiers[at].operation);
        let operation = with_values(before, wanted, &self.part)?;
        let at = match known {
            Some(at) => {
                modifiers[at].operation = operation;
                at
            }
            None => {
                modifiers.push(Modifier {
                    key: self.modifier.clone(),
                    name: self.modifier.to_string(),
                    enabled: true,
                    operation,
                });
                modifiers.len() - 1
            }
        };
        let mut modifier = modifiers.remove(at);
        if let Some(name) = &self.name {
            modifier.name.clone_from(name);
        }
        modifier.enabled = self.enabled.unwrap_or(modifier.enabled);
        let order = self.order.unwrap_or(at).min(modifiers.len());
        modifiers.insert(order, modifier);
        Ok(())
    }
}

fn find(bench: &Bench, place: &PartRef, wanted: &Key) -> Told<usize> {
    let construction = bench.part(place)?.construction.as_ref();
    let modifiers = construction.map_or(&[][..], |held| &held.modifiers);
    let found = modifiers.iter().position(|held| held.key == *wanted);
    found.ok_or_else(|| {
        let known = listed(modifiers.iter().map(|held| &held.key));
        format!("{place} has no modifier {wanted}; it has {known}")
    })
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct RemoveModifier {
    part: PartRef,
    modifier: Key,
}

impl Act for RemoveModifier {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        let at = find(bench, &self.part, &self.modifier)?;
        let Some(part) = bench.document.part_mut(&self.part) else {
            return Ok(());
        };
        let Some(mut construction) = part.construction.take() else {
            return Ok(());
        };
        construction.modifiers.remove(at);
        match construction.modifiers.is_empty() {
            true => part.mesh = construction.cage,
            false => part.construction = Some(construction),
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct ApplyModifier {
    part: PartRef,
    /// The last one to apply; all of them when absent.
    modifier: Option<Key>,
}

impl Act for ApplyModifier {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        let construction = bench.part(&self.part)?.construction.as_ref();
        let construction = construction.ok_or_else(|| format!("{} has no modifiers", self.part))?;
        let last = match &self.modifier {
            Some(modifier) => find(bench, &self.part, modifier)?,
            None => construction.modifiers.len().saturating_sub(1),
        };
        let count = (last + 1).min(construction.modifiers.len());
        let made = build(
            &bench.document,
            &self.part,
            &construction.cage.to_polymesh(),
            &construction.modifiers[..count],
            &partner_in(&bench.document),
            &mut StackCache::new(),
        );
        let Built { mesh, notes, .. } = made.ok_or("the part is gone")?;
        if let Some(note) = notes.first() {
            return Err(note.to_string());
        }
        let Some(part) = bench.document.part_mut(&self.part) else {
            return Ok(());
        };
        let Some(mut construction) = part.construction.take() else {
            return Ok(());
        };
        construction.modifiers.drain(..count);
        if construction.modifiers.is_empty() {
            part.mesh = part.mesh.rebuilt(&construction.cage, &mesh);
        } else {
            construction.cage = construction.cage.rebuilt(&construction.cage, &mesh);
            part.construction = Some(construction);
        }
        Ok(())
    }
}
