use glam::Vec3;
use modeler_figure::Bones;
use rikka_mesh_build::rims;
use rikka_polymesh::{Domain, Polymesh};
use rikka_rk3d::{Key, PartDefinition, PartRef, REGION_PREFIX};
use rustc_hash::FxHashSet;
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use crate::Told;
use crate::value::words;

const WIDEST: f32 = 45.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Half {
    Left,
    Right,
    Middle,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct Picked {
    region: Option<Key>,
    material: Option<Key>,
    faces: Option<Vec<u32>>,
    points: Option<Vec<u32>>,
    #[serde(rename = "box")]
    boxed: Option<[Vec3; 2]>,
    ball: Option<[f32; 4]>,
    bone: Option<String>,
    over: Option<f32>,
    facing: Option<Vec3>,
    within: Option<f32>,
    side: Option<Half>,
    piece: Option<Vec3>,
    rim: Option<Vec3>,
    except: Option<Box<Where>>,
    grow: Option<i32>,
}

impl Picked {
    fn names_faces(&self) -> bool {
        self.region.is_some()
            || self.material.is_some()
            || self.faces.is_some()
            || self.facing.is_some()
            || self.piece.is_some()
    }
}

/// Which points and faces of a part are meant. The fields of one object all have to hold; a
/// list means any of its members; a bare name is a region.
#[derive(Clone, Debug)]
pub struct Where(Vec<Picked>);

impl<'de> Deserialize<'de> for Where {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Where, D::Error> {
        let read = |value: Value| match value {
            Value::String(name) => Key::new(&name).map_err(words).map(|region| Picked {
                region: Some(region),
                ..Picked::default()
            }),
            value => serde_json::from_value(value).map_err(words),
        };
        let picked: Result<Vec<Picked>, String> = match Value::deserialize(deserializer)? {
            Value::Array(items) => items.into_iter().map(read).collect(),
            item => read(item).map(|picked| vec![picked]),
        };
        picked.map(Where).map_err(serde::de::Error::custom)
    }
}

/// What a [`Where`] found, by index.
#[derive(Clone, Debug)]
pub struct Chosen {
    pub points: Vec<bool>,
    pub faces: Vec<bool>,
}

impl Chosen {
    #[must_use]
    pub fn all(mesh: &Polymesh) -> Chosen {
        Chosen {
            points: vec![true; mesh.point_count()],
            faces: vec![true; mesh.face_count()],
        }
    }

    #[must_use]
    pub fn face_list(&self) -> Vec<u32> {
        listed(&self.faces)
    }

    #[must_use]
    pub fn point_list(&self) -> Vec<u32> {
        listed(&self.points)
    }

    #[must_use]
    pub fn weights(&self) -> Vec<f32> {
        self.points
            .iter()
            .map(|&chosen| f32::from(u8::from(chosen)))
            .collect()
    }
}

/// Which faces lie in a region, unless the mesh has no such region.
pub(crate) fn region_mask<'a>(mesh: &'a Polymesh, region: &Key) -> Option<&'a [bool]> {
    let name = format!("{REGION_PREFIX}{region}");
    mesh.attributes.values(&name, Domain::Face)
}

fn listed(mask: &[bool]) -> Vec<u32> {
    mask.iter()
        .enumerate()
        .filter(|(_, chosen)| **chosen)
        .map(|(index, _)| index as u32)
        .collect()
}

pub(crate) fn nearest_point(
    mesh: &Polymesh,
    at: Vec3,
    counts: impl Fn(usize) -> bool,
) -> Option<usize> {
    (0..mesh.point_count())
        .filter(|&point| counts(point))
        .min_by(|&a, &b| {
            let distance = |point: usize| mesh.positions[point].distance_squared(at);
            distance(a).total_cmp(&distance(b))
        })
}

/// What a selection is looked up in.
pub(crate) struct Ground<'a> {
    pub place: &'a PartRef,
    pub definition: &'a PartDefinition,
    pub mesh: &'a Polymesh,
    pub bones: &'a Bones,
}

impl Ground<'_> {
    fn ids(&self, name: &str, on: Domain, wanted: &[u32], what: &str) -> Told<Vec<bool>> {
        let ids = self
            .mesh
            .attributes
            .values::<rikka_polymesh::ElementId>(name, on)
            .unwrap_or_default();
        let wanted: FxHashSet<u32> = wanted.iter().copied().collect();
        let mask: Vec<bool> = ids.iter().map(|id| wanted.contains(&id.0)).collect();
        let found = mask.iter().filter(|chosen| **chosen).count();
        match found < wanted.len() {
            true => Err(format!(
                "{} of the {what} ids are not in {}; ids of removed elements are never used again",
                wanted.len() - found,
                self.place
            )),
            false => Ok(mask),
        }
    }

    fn picked(&self, picked: &Picked) -> Told<Chosen> {
        let mesh = self.mesh;
        let mut points = vec![true; mesh.point_count()];
        let mut faces: Option<Vec<bool>> = None;
        let mut keep_points = |keep: &dyn Fn(usize) -> bool| {
            for (point, chosen) in points.iter_mut().enumerate() {
                *chosen &= keep(point);
            }
        };
        let mut keep_faces = |keep: &dyn Fn(usize) -> bool| {
            let faces = faces.get_or_insert_with(|| vec![true; mesh.face_count()]);
            for (face, chosen) in faces.iter_mut().enumerate() {
                *chosen &= keep(face);
            }
        };
        if let Some([low, high]) = picked.boxed {
            let (low, high) = (low.min(high), low.max(high));
            keep_points(&|point| {
                let at = mesh.positions[point];
                at.cmpge(low).all() && at.cmple(high).all()
            });
        }
        if let Some([x, y, z, radius]) = picked.ball {
            let middle = Vec3::new(x, y, z);
            keep_points(&|point| mesh.positions[point].distance(middle) <= radius);
        }
        if let Some(side) = picked.side {
            keep_points(&|point| match (mesh.positions[point].x, side) {
                (x, Half::Left) => x > 1e-4,
                (x, Half::Right) => x < -1e-4,
                (x, Half::Middle) => x.abs() <= 1e-4,
            });
        }
        if let Some(name) = &picked.bone {
            let bone = self
                .bones
                .named(name, Some(self.place))
                .ok_or_else(|| format!("there is no bone \"{name}\""))?;
            let home = rikka_rk3d::Scope::Part(self.place.clone());
            let group = mesh.vertex_groups.groups.iter().position(|group| {
                group
                    .name
                    .parse::<rikka_rk3d::ElementRef>()
                    .is_ok_and(|joint| joint.resolved(&home) == bone)
            });
            let group = group.ok_or_else(|| format!("{} has no weights on {bone}", self.place))?;
            let over = picked.over.unwrap_or(0.5);
            keep_points(&|point| mesh.vertex_groups.weight(point, group as u32) >= over);
        }
        if let Some(ids) = &picked.points {
            let mask = self.ids(rikka_polymesh::POINT_ID, Domain::Point, ids, "point")?;
            keep_points(&|point| mask[point]);
        }
        if let Some(near) = picked.rim {
            let chain = nearest_rim(mesh, near)
                .ok_or_else(|| format!("{} is closed; it has no rim", self.place))?;
            let points: FxHashSet<u32> = chain.points.iter().copied().collect();
            keep_points(&|point| points.contains(&(point as u32)));
        }
        if let Some(region) = &picked.region {
            let mask = region_mask(mesh, region).ok_or_else(|| self.unknown_region(region))?;
            keep_faces(&|face| mask[face]);
        }
        if let Some(material) = &picked.material {
            let slots: Vec<bool> = self
                .definition
                .materials
                .iter()
                .map(|slot| slot.key == *material || slot.material.key == *material)
                .collect();
            if !slots.contains(&true) {
                return Err(format!("{} shows no material \"{material}\"", self.place));
            }
            keep_faces(&|face| {
                let slot = usize::try_from(mesh.material_index(face)).unwrap_or(0);
                slots.get(slot).copied().unwrap_or(false)
            });
        }
        if let Some(ids) = &picked.faces {
            let mask = self.ids(rikka_polymesh::FACE_ID, Domain::Face, ids, "face")?;
            keep_faces(&|face| mask[face]);
        }
        if let Some(direction) = picked.facing {
            let direction = direction
                .try_normalize()
                .ok_or("`facing` needs a direction")?;
            let least = picked.within.unwrap_or(WIDEST).to_radians().cos();
            let normals = mesh.face_normals();
            keep_faces(&|face| normals[face].dot(direction) >= least);
        }
        if let Some(near) = picked.piece {
            let components = mesh.face_components();
            let point = nearest_point(mesh, near, |_| true).ok_or("the part is empty")?;
            let touching = mesh.point_faces();
            let face = *touching
                .get(point)
                .first()
                .ok_or("no face lies near `piece`")?;
            let wanted = components.ids[face as usize];
            keep_faces(&|face| components.ids[face] == wanted);
        }
        let mut chosen = match faces {
            None => {
                let faces = (0..mesh.face_count())
                    .map(|face| {
                        mesh.face_verts(face)
                            .iter()
                            .all(|&point| points[point as usize])
                    })
                    .collect();
                Chosen { points, faces }
            }
            Some(mut faces) => {
                for (face, chosen) in faces.iter_mut().enumerate() {
                    *chosen &= mesh
                        .face_verts(face)
                        .iter()
                        .all(|&point| points[point as usize]);
                }
                Chosen {
                    points: used(mesh, &faces),
                    faces,
                }
            }
        };
        for _ in 0..picked.grow.unwrap_or(0).unsigned_abs() {
            grow(mesh, &mut chosen, picked.grow.unwrap_or(0) > 0);
        }
        if let Some(except) = &picked.except {
            let without = self.all_of(except)?;
            for (chosen, out) in chosen.faces.iter_mut().zip(&without.faces) {
                *chosen &= !out;
            }
            for (chosen, out) in chosen.points.iter_mut().zip(&without.points) {
                *chosen &= !out;
            }
        }
        Ok(chosen)
    }

    fn unknown_region(&self, region: &Key) -> String {
        let known: Vec<&str> = self
            .mesh
            .attributes
            .iter()
            .filter_map(|attribute| attribute.name.strip_prefix(REGION_PREFIX))
            .collect();
        match known.is_empty() {
            true => format!("{} has no regions; `{region}` is not known", self.place),
            false => format!(
                "{} has no region \"{region}\"; it has {}",
                self.place,
                known.join(", ")
            ),
        }
    }

    fn all_of(&self, wanted: &Where) -> Told<Chosen> {
        let mut chosen = Chosen {
            points: vec![false; self.mesh.point_count()],
            faces: vec![false; self.mesh.face_count()],
        };
        let mut by_points = vec![false; self.mesh.point_count()];
        for picked in &wanted.0 {
            let more = self.picked(picked)?;
            if !picked.names_faces() {
                for (chosen, more) in by_points.iter_mut().zip(&more.points) {
                    *chosen |= more;
                }
            }
            for (chosen, more) in chosen.points.iter_mut().zip(more.points) {
                *chosen |= more;
            }
            for (chosen, more) in chosen.faces.iter_mut().zip(more.faces) {
                *chosen |= more;
            }
        }
        for (face, chosen) in chosen.faces.iter_mut().enumerate() {
            let mut points = self.mesh.face_verts(face).iter();
            *chosen |= points.all(|&point| by_points[point as usize]);
        }
        Ok(chosen)
    }

    pub(crate) fn chosen(&self, wanted: Option<&Where>) -> Told<Chosen> {
        let Some(wanted) = wanted else {
            return Ok(Chosen::all(self.mesh));
        };
        let chosen = self.all_of(wanted)?;
        match chosen.points.contains(&true) || chosen.faces.contains(&true) {
            true => Ok(chosen),
            false => Err(format!("`where` finds nothing in {}", self.place)),
        }
    }
}

fn used(mesh: &Polymesh, faces: &[bool]) -> Vec<bool> {
    let mut points = vec![false; mesh.point_count()];
    for (face, _) in faces.iter().enumerate().filter(|(_, chosen)| **chosen) {
        for &point in mesh.face_verts(face) {
            points[point as usize] = true;
        }
    }
    points
}

fn grow(mesh: &Polymesh, chosen: &mut Chosen, outwards: bool) {
    let flip = |mask: &mut Vec<bool>| mask.iter_mut().for_each(|chosen| *chosen = !*chosen);
    if !outwards {
        flip(&mut chosen.points);
    }
    let before = chosen.points.clone();
    for face in 0..mesh.face_count() {
        let points = mesh.face_verts(face);
        if points.iter().any(|&point| before[point as usize]) {
            for &point in points {
                chosen.points[point as usize] = true;
            }
        }
    }
    if !outwards {
        flip(&mut chosen.points);
    }
    chosen.faces = (0..mesh.face_count())
        .map(|face| {
            let mut points = mesh.face_verts(face).iter();
            points.all(|&point| chosen.points[point as usize])
        })
        .collect();
}

pub(crate) fn nearest_rim(mesh: &Polymesh, near: Vec3) -> Option<rikka_mesh_build::Chain> {
    let distance = |chain: &rikka_mesh_build::Chain| {
        chain
            .points
            .iter()
            .map(|&point| mesh.positions[point as usize].distance(near))
            .fold(f32::INFINITY, f32::min)
    };
    rims(mesh)
        .into_iter()
        .min_by(|a, b| distance(a).total_cmp(&distance(b)))
}
