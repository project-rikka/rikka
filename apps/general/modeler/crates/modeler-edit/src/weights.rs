use std::collections::{BTreeMap, BTreeSet};

use glam::Vec3;
use modeler_figure::Bones;
use rikka_mesh_build::spread_values;
use rikka_mesh_check::Shell;
use rikka_model_core::{HumanBone, PartSlot};
use rikka_polymesh::{Influence, Polymesh};
use rikka_rk3d::{ElementRef, PartRef, Scope};
use rikka_spatial::closest_point_on_segment;
use serde::Deserialize;

use crate::Told;
use crate::bench::Bench;
use crate::joined::Joined;

pub(crate) const MOST_BONES: usize = 4;
const NEAR: f32 = 0.05;
const FAR: f32 = 10.0;
const FACING: f32 = 0.5;

/// What points hang on: `none`, `body` for the weights of the skin below, a bone, or several
/// bones shared by distance.
#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
pub(crate) enum Hold {
    One(String),
    Many(Vec<String>),
}

type Row = Vec<(ElementRef, f32)>;

/// The weights of the skin, to be read anywhere near it.
pub(crate) struct Skin {
    shell: Shell,
    rows: Vec<Row>,
}

impl Skin {
    pub(crate) fn of(bench: &Bench, except: Option<&PartRef>) -> Option<Skin> {
        let mut surface = Joined::default();
        let mut rows: Vec<Row> = Vec::new();
        for place in bench.skin_parts() {
            if Some(&place) == except {
                continue;
            }
            let mesh = &bench.document.part(&place)?.mesh;
            let weights = mesh.weights.as_ref()?;
            let home = Scope::Part(place.clone());
            surface.add(
                mesh.positions.iter().copied(),
                &mesh.triangles().points(mesh),
            );
            rows.extend((0..mesh.point_count()).map(|point| {
                weights
                    .row(point)
                    .map(|(joint, weight)| {
                        (weights.joints[usize::from(joint)].resolved(&home), weight)
                    })
                    .collect()
            }));
        }
        Some(Skin {
            shell: surface.shell()?,
            rows,
        })
    }

    fn at(&self, point: Vec3) -> Option<(f32, Vec3, Row)> {
        let touch = self.shell.touch(point, FAR)?;
        let corners = self.shell.triangles()[touch.triangle as usize];
        let mut row: BTreeMap<ElementRef, f32> = BTreeMap::new();
        for (corner, share) in corners.into_iter().zip(touch.weights.to_array()) {
            for (bone, weight) in &self.rows[corner as usize] {
                *row.entry(bone.clone()).or_default() += weight * share;
            }
        }
        Some((
            touch.at.distance(point),
            touch.normal,
            row.into_iter().collect(),
        ))
    }

    fn strongest(&self, point: Vec3) -> Option<ElementRef> {
        let (_, _, row) = self.at(point)?;
        row.into_iter()
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(bone, _)| bone)
    }
}

/// The vertex group of a bone, added when the mesh has none.
pub(crate) fn group(mesh: &mut Polymesh, place: &PartRef, bone: &ElementRef) -> u32 {
    let home = Scope::Part(place.clone());
    let known = mesh.vertex_groups.groups.iter().position(|group| {
        group
            .name
            .parse::<ElementRef>()
            .is_ok_and(|joint| joint.resolved(&home) == *bone)
    });
    match known {
        Some(index) => index as u32,
        None => mesh.vertex_groups.add(bone.to_string()),
    }
}

/// Keeps the strongest bones of a row and makes them add up to one.
pub(crate) fn settle(row: &mut Vec<Influence>) {
    row.retain(|influence| influence.weight > 1e-4);
    row.sort_by(|a, b| b.weight.total_cmp(&a.weight).then(a.group.cmp(&b.group)));
    row.truncate(MOST_BONES);
    let total: f32 = row.iter().map(|influence| influence.weight).sum();
    if total > 0.0 {
        row.iter_mut()
            .for_each(|influence| influence.weight /= total);
    }
    row.sort_by_key(|influence| influence.group);
}

/// Gives the marked points new weights, one row each.
pub(crate) fn set_rows(
    mesh: &mut Polymesh,
    place: &PartRef,
    points: &[bool],
    rows: impl Fn(usize) -> Option<Row>,
) {
    let named: Vec<Option<Row>> = points
        .iter()
        .enumerate()
        .map(|(point, marked)| marked.then(|| rows(point)).flatten())
        .collect();
    let mut groups: BTreeMap<ElementRef, u32> = BTreeMap::new();
    for (bone, _) in named.iter().flatten().flatten() {
        if !groups.contains_key(bone) {
            let index = group(mesh, place, bone);
            groups.insert(bone.clone(), index);
        }
    }
    let count = mesh.point_count();
    mesh.vertex_groups.ensure_weights(count);
    mesh.vertex_groups.weights.edit_rows(|point, row| {
        if let Some(named) = &named[point] {
            *row = named
                .iter()
                .map(|(bone, weight)| Influence {
                    group: groups[bone],
                    weight: *weight,
                })
                .collect();
            settle(row);
        }
    });
}

/// Weights from the skin below. Points that lie close over skin that faces the same way copy
/// it; the rest are filled in smoothly between those, so that a sleeve does not pick up the
/// chest beside it.
fn from_skin(mesh: &Polymesh, skin: &Skin, points: &[bool]) -> Vec<Option<Row>> {
    let normals = mesh.point_normals();
    let read: Vec<Option<(f32, Vec3, Row)>> = points
        .iter()
        .enumerate()
        .map(|(point, marked)| marked.then(|| skin.at(mesh.positions[point])).flatten())
        .collect();
    let mut sure: Vec<bool> = read
        .iter()
        .enumerate()
        .map(|(point, read)| {
            read.as_ref().is_some_and(|(distance, normal, _)| {
                *distance < NEAR && normal.dot(normals[point]).abs() > FACING
            })
        })
        .collect();
    let around = mesh.point_neighbours();
    let mut seen = vec![false; points.len()];
    for start in 0..points.len() {
        if !points[start] || seen[start] {
            continue;
        }
        let mut piece = vec![start];
        seen[start] = true;
        let mut at = 0;
        while at < piece.len() {
            for &next in around.get(piece[at]) {
                let next = next as usize;
                if points[next] && !std::mem::replace(&mut seen[next], true) {
                    piece.push(next);
                }
            }
            at += 1;
        }
        if !piece.iter().any(|&point| sure[point]) {
            piece.iter().for_each(|&point| sure[point] = true);
        }
    }
    let bones: Vec<ElementRef> = {
        let named = read.iter().flatten().flat_map(|(_, _, row)| row);
        let bones: BTreeSet<&ElementRef> = named.map(|(bone, _)| bone).collect();
        bones.into_iter().cloned().collect()
    };
    let known: Vec<Option<Vec<f32>>> = read
        .iter()
        .zip(&sure)
        .map(|(read, sure)| {
            let (_, _, row) = read.as_ref().filter(|_| *sure)?;
            let mut weights = vec![0.0; bones.len()];
            for (bone, weight) in row {
                if let Ok(index) = bones.binary_search(bone) {
                    weights[index] = *weight;
                }
            }
            Some(weights)
        })
        .collect();
    let filled = spread_values(mesh, points, &known, bones.len());
    known
        .into_iter()
        .zip(filled)
        .map(|(known, filled)| {
            let weights = known.or(filled)?;
            let held = bones.iter().cloned().zip(weights);
            Some(held.filter(|(_, weight)| *weight > 0.0).collect())
        })
        .collect()
}

fn by_distance(bones: &Bones, among: &[ElementRef], point: Vec3) -> Row {
    let near: Vec<(ElementRef, f32)> = among
        .iter()
        .filter_map(|bone| {
            let [start, end] = bones.reach(bone)?;
            let distance = closest_point_on_segment(point, start, end)
                .point
                .distance(point);
            Some((bone.clone(), 1.0 / distance.max(1e-3).powi(4)))
        })
        .collect();
    let total: f32 = near.iter().map(|(_, weight)| weight).sum();
    near.into_iter()
        .map(|(bone, weight)| (bone, weight / total))
        .collect()
}

fn usual(bench: &Bench, place: &PartRef) -> Told<Option<Hold>> {
    let bones = bench.bones();
    let head = || {
        bones
            .human(HumanBone::Head)
            .map(|head| Hold::One(head.to_string()))
    };
    Ok(match bench.part(place)?.definition.slot {
        PartSlot::Hair => head(),
        _ if bench.skin_parts().iter().any(|skin| skin != place) => {
            Some(Hold::One("body".to_owned()))
        }
        _ => None,
    })
}

/// Hangs the marked points on bones.
pub(crate) fn hold(
    bench: &mut Bench,
    place: &PartRef,
    mesh: &mut Polymesh,
    points: &[bool],
    how: Option<&Hold>,
) -> Told<()> {
    let usual = match how {
        Some(_) => None,
        None => usual(bench, place)?,
    };
    let Some(how) = how.or(usual.as_ref()) else {
        return Ok(());
    };
    let rows: Vec<Option<Row>> = match how {
        Hold::One(name) if name == "none" => return Ok(()),
        Hold::One(name) if name == "body" => {
            let skin = Skin::of(bench, Some(place))
                .ok_or("the body has no weights to copy; bind to a bone instead")?;
            let is_rigid = how_rigid(bench, place)?;
            match is_rigid.then(|| rigid_bone(mesh, &skin, points)).flatten() {
                Some(bone) => vec![Some(vec![(bone, 1.0)]); points.len()],
                None => from_skin(mesh, &skin, points),
            }
        }
        Hold::One(name) => {
            let bone = bench.bone(name, Some(place))?;
            vec![Some(vec![(bone, 1.0)]); points.len()]
        }
        Hold::Many(names) => {
            let among: Vec<ElementRef> = names
                .iter()
                .map(|name| bench.bone(name, Some(place)))
                .collect::<Told<_>>()?;
            let bones = bench.bones();
            mesh.positions
                .iter()
                .map(|&point| Some(by_distance(&bones, &among, point)))
                .collect()
        }
    };
    set_rows(mesh, place, points, |point| rows[point].clone());
    Ok(())
}

fn how_rigid(bench: &Bench, place: &PartRef) -> Told<bool> {
    Ok(bench.part(place)?.definition.slot == PartSlot::Accessories)
}

fn rigid_bone(mesh: &Polymesh, skin: &Skin, points: &[bool]) -> Option<ElementRef> {
    let chosen: Vec<Vec3> = mesh
        .positions
        .iter()
        .zip(points)
        .filter(|(_, marked)| **marked)
        .map(|(position, _)| *position)
        .collect();
    let middle = chosen.iter().sum::<Vec3>() / chosen.len().max(1) as f32;
    skin.strongest(middle)
}

/// Evens weights out between neighbours.
pub(crate) fn smooth(mesh: &mut Polymesh, points: &[bool], times: u32, strength: f32) {
    let around = mesh.point_neighbours();
    for _ in 0..times {
        let before = mesh.vertex_groups.weights.clone();
        mesh.vertex_groups.weights.edit_rows(|point, row| {
            let around = around.get(point);
            if !points[point] || around.is_empty() {
                return;
            }
            let mut mixed: BTreeMap<u32, f32> = BTreeMap::new();
            for influence in before.row(point) {
                *mixed.entry(influence.group).or_default() += influence.weight * (1.0 - strength);
            }
            let share = strength / around.len() as f32;
            for &other in around {
                for influence in before.row(other as usize) {
                    *mixed.entry(influence.group).or_default() += influence.weight * share;
                }
            }
            *row = mixed
                .into_iter()
                .map(|(group, weight)| Influence { group, weight })
                .collect();
            settle(row);
        });
    }
}
