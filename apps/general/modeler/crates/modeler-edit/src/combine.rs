use glam::{Mat4, Vec3};
use modeler_figure::rotation;
use rikka_mesh_boolean::{Boolean, Operation};
use rikka_polymesh::Polymesh;
use rikka_rk3d::{ElementRef, PartRef};
use serde::Deserialize;

use crate::Told;
use crate::bench::{Attach, Bench};
use crate::fit::home;
use crate::step::Act;
use crate::value::{Scale, words};
use crate::wheres::Where;

/// The mesh of one part as another one takes it: bones and materials named the way the other
/// part names them, and no ids.
pub(crate) fn taken_from(bench: &mut Bench, from: &PartRef, to: &PartRef) -> Told<Polymesh> {
    let mut mesh = bench.shown(from)?;
    mesh.clear_ids();
    if from != to {
        let home = home(from);
        for group in &mut mesh.vertex_groups.groups {
            if let Ok(bone) = group.name.parse::<ElementRef>() {
                group.name = bone.resolved(&home).to_string();
            }
        }
    }
    Ok(mesh)
}

fn with_slots(bench: &mut Bench, mesh: &mut Polymesh, from: &PartRef, to: &PartRef) -> Told<()> {
    let home = home(from);
    let materials: Vec<ElementRef> = bench
        .part(from)?
        .definition
        .materials
        .iter()
        .map(|slot| slot.material.resolved(&home))
        .collect();
    let slots: Vec<i32> = materials
        .iter()
        .map(|material| bench.slot(to, material))
        .collect::<Told<_>>()?;
    for slot in mesh.material_indices_mut() {
        *slot = slots.get((*slot).max(0) as usize).copied().unwrap_or(0);
    }
    Ok(())
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Repeat {
    part: PartRef,
    #[serde(rename = "where")]
    wanted: Option<Where>,
    count: u32,
    #[serde(default)]
    by: Vec3,
    #[serde(default)]
    turn: Vec3,
    #[serde(default)]
    around: Vec3,
    scale: Option<Scale>,
}

impl Act for Repeat {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        if !(2..=512).contains(&self.count) {
            return Err("`count` counts the original too; give 2 to 512".to_owned());
        }
        let single = taken_from(bench, &self.part, &self.part)?;
        bench.rework(&self.part, self.wanted.as_ref(), |mesh, chosen| {
            let piece = single.extract(&chosen.face_list());
            let factors = self.scale.map_or(Vec3::ONE, Scale::factors);
            let step = Mat4::from_translation(self.around + self.by)
                * Mat4::from_scale_rotation_translation(factors, rotation(self.turn), Vec3::ZERO)
                * Mat4::from_translation(-self.around);
            let mut matrix = Mat4::IDENTITY;
            for _ in 1..self.count {
                matrix = step * matrix;
                let mut copy = piece.clone();
                copy.transform(&matrix);
                mesh.append(&copy);
            }
            Ok(())
        })
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum How {
    Union,
    Subtract,
    Intersect,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Combine {
    part: PartRef,
    with: PartRef,
    how: How,
    #[serde(default)]
    keep: bool,
}

impl Act for Combine {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        if self.part == self.with {
            return Err("`with` is the part itself".to_owned());
        }
        let mut other = taken_from(bench, &self.with, &self.part)?;
        with_slots(bench, &mut other, &self.with, &self.part)?;
        let before = bench.poly(&self.part)?;
        let operation = match self.how {
            How::Union => Operation::Union,
            How::Subtract => Operation::Difference,
            How::Intersect => Operation::Intersect,
        };
        let made = Boolean::new(operation)
            .operand(&before)
            .operand(&other)
            .compute()
            .map_err(words)?
            .mesh;
        if made.face_count() == 0 {
            return Err("nothing would be left".to_owned());
        }
        bench.put(&self.part, &before, made)?;
        if !self.keep {
            bench.discard(&self.with)?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Detach {
    part: PartRef,
    #[serde(rename = "where")]
    wanted: Where,
    to: PartRef,
    #[serde(default)]
    copy: bool,
    #[serde(flatten)]
    attach: Attach,
}

impl Act for Detach {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        if self.part == self.to {
            return Err("`to` is the part itself".to_owned());
        }
        let whole = bench.poly(&self.part)?;
        let chosen = bench.chosen(&self.part, &whole, Some(&self.wanted))?;
        let faces = chosen.face_list();
        if faces.is_empty() || (faces.len() == whole.face_count() && !self.copy) {
            return Err("`where` holds no face, or all of them".to_owned());
        }
        let definition = &bench.part(&self.part)?.definition;
        let (slot, layer) = (definition.slot, definition.layer);
        let mut taken = taken_from(bench, &self.part, &self.to)?;
        if bench.document.part(&self.to).is_none() {
            bench.begin(&self.to, slot, layer)?;
        }
        with_slots(bench, &mut taken, &self.part, &self.to)?;
        let before = bench.poly(&self.to)?;
        let mut after = before.clone();
        after.append(&taken.extract(&faces));
        bench.put(&self.to, &before, after)?;
        bench.restyle(&self.to, &self.attach)?;
        if !self.copy {
            bench.rework(&self.part, None, |mesh, _| {
                let keep: Vec<bool> = chosen.faces.iter().map(|chosen| !chosen).collect();
                mesh.retain_faces(&keep);
                mesh.remove_loose();
                Ok(())
            })?;
            crate::mesh::drop_unused_slots(bench, &self.part)?;
        }
        crate::mesh::drop_unused_slots(bench, &self.to)
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Join {
    part: PartRef,
    with: Vec<PartRef>,
}

impl Act for Join {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        for other in &self.with {
            if *other == self.part {
                return Err("`with` names the part itself".to_owned());
            }
            if !bench.part(other)?.definition.bones.is_empty() {
                return Err(format!(
                    "{other} has bones of its own; bind it to bones of the body before joining"
                ));
            }
            let mut taken = taken_from(bench, other, &self.part)?;
            with_slots(bench, &mut taken, other, &self.part)?;
            let before = bench.poly(&self.part)?;
            let mut after = before.clone();
            after.append(&taken);
            bench.put(&self.part, &before, after)?;
            bench.discard(other)?;
        }
        Ok(())
    }
}
