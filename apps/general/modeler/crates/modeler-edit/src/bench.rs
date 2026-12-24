use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use glam::{Quat, Vec3};
use modeler_figure::Bones;
use rikka_model_core::PartSlot;
use rikka_polymesh::{Attribute, CUSTOM_NORMAL, Domain, ElementId, POINT_ID, Polymesh, Values};
use rikka_rk3d::{
    Document, ElementRef, Key, KeyMaker, Lineage, Material, Materials, Mesh, Outfit,
    OutfitDefinition, Owner, PaintView, Part, PartDefinition, PartMaterial, PartRef, REGION_PREFIX,
    Scope,
};
use rustc_hash::FxHashMap;
use serde::Deserialize;

use crate::Told;
use crate::look;
use crate::step::Step;
use crate::value::words;
use crate::weights::{self, Hold};
use crate::wheres::{Chosen, Ground, Where, region_mask};

/// A reference picture and where it hangs.
#[derive(Clone, Debug)]
pub struct Sight {
    pub bytes: Arc<[u8]>,
    pub view: PaintView,
}

/// What steps may use besides the document.
#[derive(Clone, Debug, Default)]
pub struct Supplies {
    pub references: BTreeMap<Key, Sight>,
}

/// A document after all steps, and what is worth saying about them.
#[derive(Clone, Debug)]
pub struct Applied {
    pub document: Document,
    pub notes: Vec<String>,
}

/// Why nothing was changed. Without a step, the result as a whole does not hold together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub step: Option<usize>,
    pub reason: String,
}

/// Runs every step on a copy of the document.
pub fn apply(document: &Document, steps: &[Step], supplies: &Supplies) -> Result<Applied, Refusal> {
    let mut bench = Bench {
        document: document.clone(),
        supplies,
        notes: Vec::new(),
    };
    for (index, step) in steps.iter().enumerate() {
        let ran = step.run(&mut bench).and_then(|()| bench.refresh());
        ran.map_err(|reason| Refusal {
            step: Some(index),
            reason,
        })?;
    }
    let report = bench.document.validate();
    if !report.is_empty() {
        return Err(Refusal {
            step: None,
            reason: format!("the model would contradict itself: {report}"),
        });
    }
    Ok(Applied {
        document: bench.document,
        notes: bench.notes,
    })
}

/// Names joints on the other side of the figure.
pub(crate) fn partner_in(document: &Document) -> impl Fn(&PartRef, &str) -> Option<String> + use<> {
    let bones = Bones::of(document);
    move |place, name| {
        let home = Scope::Part(place.clone());
        let bone = name.parse::<ElementRef>().ok()?.resolved(&home);
        bones.partner(&bone).map(ToString::to_string)
    }
}

/// Makes every finished mesh fit its cage and modifiers, and tells what did not work out.
pub fn rebuild(document: &mut Document) -> Told<Vec<String>> {
    if document
        .parts()
        .all(|(_, part)| part.construction.is_none())
    {
        return Ok(Vec::new());
    }
    let partner = partner_in(document);
    let rebuilt = rikka_rk3d_build::rebuild(document, &partner).map_err(words)?;
    let levels = rebuilt.without_levels.iter();
    Ok(rebuilt
        .notes
        .iter()
        .map(ToString::to_string)
        .chain(levels.map(|place| format!("{place} lost its lighter meshes")))
        .collect())
}

/// The document with another mesh in the place of the one people edit of a part.
pub fn with_mesh(document: &Document, place: &PartRef, mesh: Polymesh) -> Told<Document> {
    let supplies = Supplies::default();
    let mut bench = Bench {
        document: document.clone(),
        supplies: &supplies,
        notes: Vec::new(),
    };
    let before = bench.poly(place)?;
    bench.put(place, &before, mesh)?;
    Ok(bench.document)
}

pub(crate) struct Bench<'a> {
    pub(crate) document: Document,
    pub(crate) supplies: &'a Supplies,
    pub(crate) notes: Vec<String>,
}

/// Where new faces go and what they get.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub(crate) struct Attach {
    slot: Option<PartSlot>,
    layer: Option<i32>,
    material: Option<String>,
    region: Option<Key>,
    bind: Option<Hold>,
    mirror: bool,
}

impl Attach {
    pub(crate) fn is_mirrored(&self) -> bool {
        self.mirror
    }
}

fn usual_layer(slot: PartSlot) -> i32 {
    match slot {
        PartSlot::Body | PartSlot::Face => 0,
        PartSlot::InnerTop | PartSlot::InnerBottom => 10,
        PartSlot::Legwear => 12,
        PartSlot::Top => 20,
        PartSlot::Bottom => 22,
        PartSlot::Gloves | PartSlot::Shoes => 25,
        PartSlot::Hair => 40,
        PartSlot::Accessories => 50,
        PartSlot::Other => 30,
    }
}

pub(crate) fn listed(names: impl IntoIterator<Item = impl ToString>) -> String {
    let names: Vec<String> = names.into_iter().map(|name| name.to_string()).collect();
    match names.is_empty() {
        true => "none".to_owned(),
        false => names.join(", "),
    }
}

fn carry_normals(before: &Polymesh, after: &mut Polymesh) {
    if !before.attributes.contains(CUSTOM_NORMAL) || after.corner_count() == 0 {
        return;
    }
    let ids = |mesh: &Polymesh| -> Vec<ElementId> {
        mesh.attributes
            .values::<ElementId>(POINT_ID, Domain::Point)
            .map(<[ElementId]>::to_vec)
            .unwrap_or_default()
    };
    let old: FxHashMap<u32, Vec3> = ids(before)
        .into_iter()
        .map(|id| id.0)
        .zip(before.point_normals())
        .collect();
    let new = after.point_normals();
    let ids = ids(after);
    let turns: Vec<Option<Quat>> = new
        .iter()
        .enumerate()
        .map(|(point, &normal)| {
            let old = *old.get(&ids.get(point)?.0)?;
            let is_usable = old.length_squared() > 0.5 && normal.length_squared() > 0.5;
            is_usable.then(|| Quat::from_rotation_arc(old, normal))
        })
        .collect();
    let corners = after.corner_verts.clone();
    for (normal, &point) in after.custom_normals_mut().iter_mut().zip(&corners) {
        let point = point as usize;
        *normal = match turns[point] {
            Some(turn) => (turn * *normal).normalize_or(new[point]),
            None => new[point],
        };
    }
}

impl Bench<'_> {
    pub(crate) fn note(&mut self, note: impl Into<String>) {
        self.notes.push(note.into());
    }

    fn refresh(&mut self) -> Told<()> {
        let notes = rebuild(&mut self.document)?;
        self.notes.extend(notes);
        Ok(())
    }

    pub(crate) fn bones(&self) -> Bones {
        Bones::of(&self.document)
    }

    pub(crate) fn bone(&self, name: &str, part: Option<&PartRef>) -> Told<ElementRef> {
        self.bones()
            .named(name, part)
            .ok_or_else(|| format!("there is no bone \"{name}\""))
    }

    pub(crate) fn part(&self, place: &PartRef) -> Told<&Part> {
        self.document.part(place).ok_or_else(|| {
            let known = listed(self.document.parts().map(|(place, _)| place));
            format!("there is no part {place}; the parts are {known}")
        })
    }

    pub(crate) fn definition(&mut self, place: &PartRef) -> Told<&mut PartDefinition> {
        self.part(place)?;
        self.document
            .part_mut(place)
            .map(|part| &mut part.definition)
            .ok_or_else(|| format!("there is no part {place}"))
    }

    pub(crate) fn materials(&mut self, owner: &Owner) -> Told<&mut Materials> {
        self.document
            .materials_mut(owner)
            .ok_or_else(|| format!("there is no outfit \"{}\"", owner.as_str()))
    }

    pub(crate) fn chosen(
        &self,
        place: &PartRef,
        mesh: &Polymesh,
        wanted: Option<&Where>,
    ) -> Told<Chosen> {
        let ground = Ground {
            place,
            definition: &self.part(place)?.definition,
            mesh,
            bones: &self.bones(),
        };
        ground.chosen(wanted)
    }

    /// The mesh that is edited: the cage of a part with modifiers.
    pub(crate) fn poly(&self, place: &PartRef) -> Told<Polymesh> {
        Ok(self.part(place)?.edited_mesh().to_polymesh())
    }

    /// The finished mesh of a part, for others to fit to.
    pub(crate) fn shown(&self, place: &PartRef) -> Told<Polymesh> {
        Ok(self.part(place)?.mesh.to_polymesh())
    }

    /// The part as if its cage were all there is.
    pub(crate) fn bare(&self, place: &PartRef) -> Told<Part> {
        let part = self.part(place)?;
        Ok(Part::new(
            part.definition.clone(),
            part.edited_mesh().clone(),
        ))
    }

    /// Changes the mesh of a part, starting from what `wanted` selects.
    pub(crate) fn rework(
        &mut self,
        place: &PartRef,
        wanted: Option<&Where>,
        change: impl FnOnce(&mut Polymesh, &Chosen) -> Told<()>,
    ) -> Told<()> {
        let before = self.poly(place)?;
        let chosen = self.chosen(place, &before, wanted)?;
        let mut after = before.clone();
        change(&mut after, &chosen)?;
        self.put(place, &before, after)
    }

    pub(crate) fn put(
        &mut self,
        place: &PartRef,
        before: &Polymesh,
        mut after: Polymesh,
    ) -> Told<()> {
        if after.positions.iter().any(|position| !position.is_finite()) {
            return Err(format!("{place} would get points at no finite place"));
        }
        after.ensure_edges();
        carry_normals(before, &mut after);
        let dropped = {
            let part = self
                .document
                .part_mut(place)
                .ok_or_else(|| format!("there is no part {place}"))?;
            let edited = part.edited_mesh_mut();
            let kept = edited.with_edits(&after);
            *edited = match kept {
                Ok(mesh) => mesh,
                Err(_) => Mesh::from_polymesh(&after, Lineage::random().map_err(words)?),
            };
            std::mem::take(&mut part.levels).len()
        };
        if dropped > 0 {
            self.note(format!("{place} lost its {dropped} lighter meshes"));
        }
        Ok(())
    }

    pub(crate) fn ensure_owner(&mut self, owner: &Owner) {
        if let Owner::Outfit(key) = owner
            && !self.document.outfits.contains_key(key)
        {
            let outfit = Outfit {
                definition: OutfitDefinition::new(key.as_str()),
                ..Outfit::default()
            };
            self.document.outfits.insert(key.clone(), outfit);
            self.note(format!("made the outfit {key}"));
        }
    }

    pub(crate) fn wear(&mut self, place: &PartRef) {
        match &place.owner {
            Owner::Body => {
                self.document.body.definition.wear.insert(place.clone());
            }
            Owner::Outfit(key) => {
                if let Some(outfit) = self.document.outfits.get_mut(key) {
                    outfit.definition.wear.insert(place.clone());
                }
            }
        }
    }

    fn insert(&mut self, place: &PartRef, part: Part) {
        self.ensure_owner(&place.owner);
        if let Some(parts) = self.document.parts_mut(&place.owner) {
            parts.insert(place.part.clone(), Arc::new(part));
        }
        self.wear(place);
    }

    /// Makes a part without faces.
    pub(crate) fn begin(&mut self, place: &PartRef, slot: PartSlot, layer: i32) -> Told<()> {
        let part = Part::new(
            PartDefinition {
                layer,
                ..PartDefinition::new(place.part.as_str(), slot)
            },
            Mesh::new(Lineage::random().map_err(words)?),
        );
        self.insert(place, part);
        Ok(())
    }

    /// Takes a part away together with everything that names it.
    pub(crate) fn discard(&mut self, place: &PartRef) -> Told<()> {
        self.part(place)?;
        if let Some(parts) = self.document.parts_mut(&place.owner) {
            parts.remove(&place.part);
        }
        self.document.drop_broken_references();
        Ok(())
    }

    /// The full reference of a material named by its key or in full, made if it is new.
    pub(crate) fn material(&mut self, owner: &Owner, name: &str) -> Told<ElementRef> {
        let reference = ElementRef::named(name, owner).map_err(words)?;
        let Scope::Owner(holder) = &reference.scope else {
            return Err(format!("{reference} is no material; write owner#key"));
        };
        self.ensure_owner(holder);
        let key = reference.key.clone();
        let materials = self.materials(holder)?;
        if !materials.materials.contains_key(&key) {
            materials
                .materials
                .insert(key.clone(), look::fresh(key.as_str()));
            self.note(format!("made the material {reference}"));
        }
        Ok(reference)
    }

    pub(crate) fn material_mut(&mut self, reference: &ElementRef) -> Told<&mut Material> {
        let Scope::Owner(owner) = &reference.scope else {
            return Err(format!("{reference} is no material"));
        };
        let owner = owner.clone();
        self.materials(&owner)?
            .materials
            .get_mut(&reference.key)
            .ok_or_else(|| format!("there is no material {reference}"))
    }

    /// The slot of a part that shows a material, added when there is none.
    pub(crate) fn slot(&mut self, place: &PartRef, material: &ElementRef) -> Told<i32> {
        let home = Scope::Part(place.clone());
        let slots = &mut self.definition(place)?.materials;
        let known = slots
            .iter()
            .position(|slot| slot.material.resolved(&home) == *material);
        let index = match known {
            Some(index) => index,
            None => {
                let mut keys = KeyMaker::with_taken(slots.iter().map(|slot| &slot.key));
                let key = keys.make(material.key.as_str(), "material");
                slots.push(PartMaterial {
                    key,
                    material: material.clone(),
                });
                slots.len() - 1
            }
        };
        i32::try_from(index).map_err(words)
    }

    /// Gives a part the slot and the layer that were asked for.
    pub(crate) fn restyle(&mut self, place: &PartRef, attach: &Attach) -> Told<()> {
        let definition = self.definition(place)?;
        definition.slot = attach.slot.unwrap_or(definition.slot);
        definition.layer = attach.layer.unwrap_or(definition.layer);
        Ok(())
    }

    /// Puts new faces into a part, which is made if it is not there yet.
    pub(crate) fn add(&mut self, place: &PartRef, made: Polymesh, attach: &Attach) -> Told<()> {
        let mut made = made;
        made.ensure_edges();
        if attach.mirror {
            let copy = rikka_mesh_build::mirrored(&made, rikka_mesh_build::Axis::X, &|_| None);
            made.append(&copy);
        }
        if self.document.part(place).is_none() {
            let slot = attach.slot.unwrap_or(PartSlot::Other);
            self.begin(place, slot, attach.layer.unwrap_or(usual_layer(slot)))?;
        } else {
            self.restyle(place, attach)?;
        }
        let material = match &attach.material {
            Some(name) => Some(self.material(&place.owner, name)?),
            None if self.part(place)?.definition.materials.is_empty() => {
                Some(self.material(&place.owner, place.part.as_str())?)
            }
            None => None,
        };
        let slot = match &material {
            Some(material) => self.slot(place, material)?,
            None => 0,
        };
        made.material_indices_mut().fill(slot);
        let before = self.poly(place)?;
        if let Some(name) = before.uv_maps.names.first()
            && let Some(own) = made.uv_maps.names.first().cloned()
            && own != *name
            && let Some(values) = made.uv_map(&own).map(<[glam::Vec2]>::to_vec)
        {
            made.remove_attribute(&own);
            made.add_uv_map(name.clone(), values);
        }
        let (old_points, old_faces) = (before.point_count(), before.face_count());
        let mut after = before.clone();
        after.append(&made);
        if let Some(region) = &attach.region {
            mark_region(&mut after, region, |face| face >= old_faces);
        }
        let fresh: Vec<bool> = (0..after.point_count())
            .map(|at| at >= old_points)
            .collect();
        if attach.bind.is_some() || !made.vertex_groups.has_weights() {
            weights::hold(self, place, &mut after, &fresh, attach.bind.as_ref())?;
        }
        self.put(place, &before, after)
    }

    pub(crate) fn uv_name(&self, place: &PartRef) -> String {
        self.document
            .part(place)
            .and_then(|part| part.edited_mesh().uv_maps.first())
            .map_or_else(|| "uv".to_owned(), |map| map.key.to_string())
    }

    /// The parts of the body that clothes lie on.
    pub(crate) fn skin_parts(&self) -> BTreeSet<PartRef> {
        self.document
            .body
            .parts
            .iter()
            .filter(|(_, part)| {
                matches!(part.definition.slot, PartSlot::Body | PartSlot::Face)
                    && part.mesh.weights.is_some()
            })
            .map(|(key, _)| PartRef::new(Owner::Body, key.clone()))
            .collect()
    }
}

pub(crate) fn mark_region(mesh: &mut Polymesh, region: &Key, marked: impl Fn(usize) -> bool) {
    let known =
        region_mask(mesh, region).map_or_else(|| vec![false; mesh.face_count()], <[bool]>::to_vec);
    let mask = known
        .into_iter()
        .enumerate()
        .map(|(face, known)| known || marked(face))
        .collect();
    mesh.attributes.insert(Attribute::new(
        format!("{REGION_PREFIX}{region}"),
        Domain::Face,
        Values::Bool(mask),
    ));
}

/// The points and faces of a part that `wanted` means.
pub fn chosen(document: &Document, place: &PartRef, wanted: Option<&Where>) -> Told<Chosen> {
    let part = document
        .part(place)
        .ok_or_else(|| format!("there is no part {place}"))?;
    let ground = Ground {
        place,
        definition: &part.definition,
        mesh: &part.mesh.to_polymesh(),
        bones: &Bones::of(document),
    };
    ground.chosen(wanted)
}
