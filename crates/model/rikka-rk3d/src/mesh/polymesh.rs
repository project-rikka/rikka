use std::collections::BTreeMap;

use glam::Vec3;
use rikka_polymesh::{
    Attribute as Layer, Domain, ElementId, FACE_ID, Influence, MATERIAL_INDEX, POINT_ID, Polymesh,
    SHARP_EDGE, SHARP_FACE, ShapeKey, UV_SEAM, Values, VertexGroup, VertexWeights,
};
use rustc_hash::{FxHashMap, FxHashSet};

use super::{
    Attribute, AttributeValues, ColorDeltas, ColorLayer, CornerDeltas, CornerId, EdgeFlags,
    ElementKind, InBetween, Mesh, Morph, MorphShape, Region, Skinning, Spherical, UvMap, Weights,
};
use crate::array::{Array, Element};
use crate::digest::Lineage;
use crate::key::{Key, KeyMaker};
use crate::reference::ElementRef;

/// What the face mask of a region is called in a polygon mesh, before the key of the region.
pub const REGION_PREFIX: &str = ".region.";
const DRAW_ORDER: &str = ".draw_order";
const SKINNING: &str = ".skinning";
const OUTLINE_SCALE: &str = ".outline_scale";
const SPHERICAL: [&str; 3] = [".sdef_center", ".sdef_first", ".sdef_second"];
const BETWEEN: char = '/';
const BASIS: &str = "Basis";

/// The polygon mesh carries no ids, so nothing tells which elements were there before.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("the mesh lost the ids of its points or faces")]
pub struct IdLost;

fn domain(on: ElementKind) -> Domain {
    match on {
        ElementKind::Point => Domain::Point,
        ElementKind::Edge => Domain::Edge,
        ElementKind::Face => Domain::Face,
        ElementKind::Corner => Domain::Corner,
    }
}

fn kind(domain: Domain) -> ElementKind {
    match domain {
        Domain::Point => ElementKind::Point,
        Domain::Edge => ElementKind::Edge,
        Domain::Face => ElementKind::Face,
        Domain::Corner => ElementKind::Corner,
    }
}

impl Mesh {
    /// The mesh as modelling operators take it. Bones become vertex groups named like their
    /// references, regions face masks, and morphs shape keys named by their keys.
    #[must_use]
    pub fn to_polymesh(&self) -> Polymesh {
        let mut mesh = Polymesh {
            positions: self.positions.to_vec(),
            edges: self
                .edges
                .iter()
                .filter_map(|&[a, b]| {
                    Some([self.point_index(a)? as u32, self.point_index(b)? as u32])
                })
                .collect(),
            face_offsets: self.face_offsets.to_vec(),
            corner_verts: self.corners.to_vec(),
            corner_edges: vec![0; self.corner_count()],
            ..Polymesh::default()
        };
        let listed = mesh.edges.len();
        mesh.ensure_edges();
        let mut attach = |name: &str, on: Domain, values: Values| {
            mesh.attributes.insert(Layer::new(name, on, values));
        };
        let ids = |ids: &Array<u32>| Values::Id(ids.iter().map(|&id| ElementId(id)).collect());
        attach(POINT_ID, Domain::Point, ids(&self.points));
        attach(FACE_ID, Domain::Face, ids(&self.faces));
        if !self.face_materials.is_empty() {
            let slots = self.face_materials.iter().map(|&slot| i32::from(slot));
            attach(MATERIAL_INDEX, Domain::Face, Values::Int(slots.collect()));
        }
        if !self.flat_faces.is_empty() {
            attach(
                SHARP_FACE,
                Domain::Face,
                Values::Bool(self.mask(&self.flat_faces)),
            );
        }
        if !self.draw_order.is_empty() {
            let mut ranks = vec![0; self.face_count()];
            for (rank, face) in self.drawn_faces().into_iter().enumerate() {
                ranks[face as usize] = rank as i32 + 1;
            }
            attach(DRAW_ORDER, Domain::Face, Values::Int(ranks));
        }
        for (key, region) in &self.regions {
            let name = format!("{REGION_PREFIX}{key}");
            attach(&name, Domain::Face, Values::Bool(self.mask(&region.faces)));
        }
        if !self.normals.is_empty() {
            let normals = Values::Vec3(self.normals.to_vec());
            attach(rikka_polymesh::CUSTOM_NORMAL, Domain::Corner, normals);
        }
        if !self.skinning.is_empty() {
            let codes = self.skinning.iter().map(|&code| i32::from(code));
            attach(SKINNING, Domain::Point, Values::Int(codes.collect()));
        }
        if !self.outline_scale.is_empty() {
            let scales = Values::Float(self.outline_scale.to_vec());
            attach(OUTLINE_SCALE, Domain::Point, scales);
        }
        if !self.spherical.points.is_empty() {
            let spherical = &self.spherical;
            let columns = [
                &spherical.centers,
                &spherical.first_radii,
                &spherical.second_radii,
            ];
            for (name, column) in SPHERICAL.into_iter().zip(columns) {
                let mut values = vec![Vec3::ZERO; self.point_count()];
                for (&id, &value) in spherical.points.iter().zip(column.iter()) {
                    if let Some(point) = self.point_index(id) {
                        values[point] = value;
                    }
                }
                attach(name, Domain::Point, Values::Vec3(values));
            }
        }
        for (key, attribute) in &self.attributes {
            let values = match &attribute.values {
                AttributeValues::Bool(values) => {
                    Values::Bool(values.iter().map(|&value| value != 0).collect())
                }
                AttributeValues::Integer(values) => Values::Int(values.to_vec()),
                AttributeValues::Float(values) => Values::Float(values.to_vec()),
                AttributeValues::Float2(values) => Values::Vec2(values.to_vec()),
                AttributeValues::Float3(values) => Values::Vec3(values.to_vec()),
                AttributeValues::Color(values) => Values::Color(values.to_vec()),
            };
            attach(
                self.attribute_name(key, attribute),
                domain(attribute.on),
                values,
            );
        }
        for map in &self.uv_maps {
            mesh.add_uv_map(map.key.as_str(), map.values.to_vec());
            if !map.pins.is_empty() {
                let pins = mesh.uv_pins_mut(map.key.as_str());
                for (pin, &held) in pins.iter_mut().zip(map.pins.iter()) {
                    *pin = held != 0;
                }
            }
        }
        for layer in &self.colors {
            let values = layer.values.to_vec();
            mesh.add_color_attribute(layer.key.as_str(), domain(layer.on), values);
        }
        for (edge, &flags) in self.edge_flags.iter().enumerate().take(listed) {
            let flags = EdgeFlags::from_bits(flags).unwrap_or_default();
            if flags.contains(EdgeFlags::SEAM) {
                mesh.uv_seams_mut()[edge] = true;
            }
            if flags.contains(EdgeFlags::SHARP) {
                mesh.sharp_edges_mut()[edge] = true;
            }
        }
        for attribute in mesh.attributes.iter_mut() {
            if attribute.domain == Domain::Edge {
                attribute.values.resize(mesh.edges.len());
            }
        }
        if let Some(weights) = &self.weights {
            mesh.vertex_groups.groups = weights
                .joints
                .iter()
                .map(|joint| VertexGroup::new(joint.to_string()))
                .collect();
            let mut rows = VertexWeights::new();
            for point in 0..self.point_count() {
                rows.push_row(weights.row(point).map(|(group, weight)| Influence {
                    group: u32::from(group),
                    weight,
                }));
            }
            mesh.vertex_groups.weights = rows;
        }
        if !self.morphs.is_empty() {
            mesh.shape_keys
                .add(ShapeKey::new(BASIS, self.positions.to_vec()));
            for morph in &self.morphs {
                let mut key = ShapeKey::new(morph.key.as_str(), self.moved(&morph.shape));
                (key.value, key.min, key.max) = (morph.default, morph.min, morph.max);
                mesh.shape_keys.add(key);
                for (name, between) in &morph.between {
                    let name = format!("{}{BETWEEN}{name}", morph.key);
                    mesh.shape_keys
                        .add(ShapeKey::new(name, self.moved(&between.shape)));
                }
            }
        }
        mesh
    }

    /// Reads a mesh that no document held before, with ids of its own.
    #[must_use]
    pub fn from_polymesh(polymesh: &Polymesh, lineage: Lineage) -> Mesh {
        Edited::new(&Mesh::new(lineage), polymesh).finish()
    }

    /// Takes an edited copy of this mesh back. Elements that kept their ids keep every value
    /// that did not change bit for bit; the others get new ids.
    pub fn with_edits(&self, edited: &Polymesh) -> Result<Mesh, IdLost> {
        let has = |name: &str, on: Domain| edited.attributes.values::<ElementId>(name, on);
        let is_lost = (edited.point_count() > 0 && has(POINT_ID, Domain::Point).is_none())
            || (edited.face_count() > 0 && has(FACE_ID, Domain::Face).is_none());
        match is_lost {
            true => Err(IdLost),
            false => Ok(Edited::new(self, edited).finish()),
        }
    }

    /// Takes the mesh that modifiers made from `cage` in place of this one. While faces join the
    /// same points as before, every point and face keeps its id; otherwise all of them get new
    /// ones. Names come from the cage.
    #[must_use]
    pub fn rebuilt(&self, cage: &Mesh, made: &Polymesh) -> Mesh {
        let is_joined_alike = self.point_count() == made.point_count()
            && self.face_offsets[..] == made.face_offsets[..]
            && self.corners[..] == made.corner_verts[..];
        let mut made = made.clone();
        for (name, on, ids) in [
            (POINT_ID, Domain::Point, &self.points),
            (FACE_ID, Domain::Face, &self.faces),
        ] {
            let ids = match is_joined_alike {
                true => ids.iter().map(|&id| ElementId(id)).collect(),
                false => vec![ElementId::NONE; made.domain_len(on)],
            };
            made.attributes
                .insert(Layer::new(name, on, Values::Id(ids)));
        }
        let named = Mesh {
            lineage: self.lineage,
            derived_from: self.derived_from,
            next_point_id: self.next_point_id,
            next_face_id: self.next_face_id,
            points: self.points.clone(),
            positions: self.positions.clone(),
            faces: self.faces.clone(),
            edges: Array::new(),
            morphs: cage.morphs.iter().map(Morph::without_shapes).collect(),
            ..cage.clone()
        };
        Edited::new(&named, &made).finish()
    }

    fn attribute_name<'a>(&'a self, key: &'a Key, attribute: &'a Attribute) -> &'a str {
        let is_plain = !attribute.name.is_empty()
            && !attribute.name.starts_with('.')
            && self
                .attributes
                .values()
                .filter(|other| other.name == attribute.name)
                .count()
                == 1
            && self.uv_map(&attribute.name).is_none()
            && !self
                .colors
                .iter()
                .any(|layer| layer.key.as_str() == attribute.name);
        match is_plain {
            true => &attribute.name,
            false => key.as_str(),
        }
    }

    fn mask(&self, faces: &[u32]) -> Vec<bool> {
        let mut mask = vec![false; self.face_count()];
        for &id in faces {
            if let Some(face) = self.face_index(id) {
                mask[face] = true;
            }
        }
        mask
    }

    fn moved(&self, shape: &MorphShape) -> Vec<Vec3> {
        let mut positions = self.positions.to_vec();
        for (&id, &delta) in shape.points.iter().zip(shape.positions.iter()) {
            if let Some(point) = self.point_index(id) {
                positions[point] += delta;
            }
        }
        positions
    }
}

fn bits(value: Vec3) -> [u32; 3] {
    (value + Vec3::ZERO).to_array().map(f32::to_bits)
}

struct Edited<'a> {
    original: &'a Mesh,
    polymesh: &'a Polymesh,
    points: Vec<u32>,
    faces: Vec<u32>,
    point_order: Vec<u32>,
    face_order: Vec<u32>,
    corner_order: Vec<u32>,
    next_point_id: u32,
    next_face_id: u32,
}

fn identify(ids: Option<&[ElementId]>, count: usize, known: &[u32], next: u32) -> Identified {
    let mut seen = FxHashSet::default();
    let mut next = next;
    let mut pairs: Vec<(u32, u32)> = (0..count)
        .map(|index| {
            let kept = ids
                .and_then(|ids| ids.get(index))
                .map(|id| id.0)
                .filter(|id| known.binary_search(id).is_ok() && seen.insert(*id));
            let id = kept.unwrap_or_else(|| {
                next += 1;
                next - 1
            });
            (id, index as u32)
        })
        .collect();
    pairs.sort_unstable();
    Identified {
        ids: pairs.iter().map(|(id, _)| *id).collect(),
        order: pairs.iter().map(|(_, index)| *index).collect(),
        next,
    }
}

struct Identified {
    ids: Vec<u32>,
    order: Vec<u32>,
    next: u32,
}

impl<'a> Edited<'a> {
    fn new(original: &'a Mesh, polymesh: &'a Polymesh) -> Edited<'a> {
        let ids = |name: &str, on: Domain| polymesh.attributes.values::<ElementId>(name, on);
        let points = identify(
            ids(POINT_ID, Domain::Point),
            polymesh.point_count(),
            &original.points,
            original.next_point_id,
        );
        let faces = identify(
            ids(FACE_ID, Domain::Face),
            polymesh.face_count(),
            &original.faces,
            original.next_face_id,
        );
        let corner_order = faces
            .order
            .iter()
            .flat_map(|&face| polymesh.face(face as usize))
            .map(|corner| corner as u32)
            .collect();
        Edited {
            original,
            polymesh,
            points: points.ids,
            faces: faces.ids,
            point_order: points.order,
            face_order: faces.order,
            corner_order,
            next_point_id: points.next,
            next_face_id: faces.next,
        }
    }

    fn order(&self, on: Domain) -> &[u32] {
        match on {
            Domain::Point => &self.point_order,
            Domain::Face => &self.face_order,
            Domain::Corner => &self.corner_order,
            Domain::Edge => &[],
        }
    }

    fn picked<T: Element>(&self, on: Domain, values: &[T]) -> Array<T> {
        self.order(on)
            .iter()
            .map(|&index| values[index as usize])
            .collect()
    }

    fn listed_faces(&self, mask: &[bool]) -> Array<u32> {
        self.faces
            .iter()
            .zip(&self.face_order)
            .filter(|(_, face)| mask[**face as usize])
            .map(|(&id, _)| id)
            .collect()
    }

    fn finish(self) -> Mesh {
        let polymesh = self.polymesh;
        let mut ranks = vec![0u32; polymesh.point_count()];
        for (rank, &point) in self.point_order.iter().enumerate() {
            ranks[point as usize] = rank as u32;
        }
        let mut offsets = vec![0u32];
        for &face in &self.face_order {
            let size = polymesh.face_size(face as usize) as u32;
            offsets.push(offsets[offsets.len() - 1] + size);
        }
        let mut mesh = Mesh {
            derived_from: self.original.derived_from,
            next_point_id: self.next_point_id,
            next_face_id: self.next_face_id,
            points: Array::from(self.points.clone()),
            positions: self.picked(Domain::Point, &polymesh.positions),
            faces: Array::from(self.faces.clone()),
            face_offsets: Array::from(offsets),
            corners: self
                .corner_order
                .iter()
                .map(|&corner| ranks[polymesh.corner_verts[corner as usize] as usize])
                .collect(),
            ..Mesh::new(self.original.lineage)
        };
        self.surface(&mut mesh);
        self.layers(&mut mesh);
        self.edges(&mut mesh, &ranks);
        self.weights(&mut mesh);
        self.morphs(&mut mesh);
        mesh
    }

    fn surface(&self, mesh: &mut Mesh) {
        let polymesh = self.polymesh;
        if let Some(slots) = polymesh.material_indices()
            && slots.iter().any(|&slot| slot > 0)
        {
            mesh.face_materials = self
                .face_order
                .iter()
                .map(|&face| u16::try_from(slots[face as usize].max(0)).unwrap_or(u16::MAX))
                .collect();
        }
        if let Some(flat) = polymesh.sharp_faces() {
            mesh.flat_faces = self.listed_faces(flat);
        }
        if let Some(ranks) = polymesh.attributes.values::<i32>(DRAW_ORDER, Domain::Face) {
            let mut drawn: Vec<(u32, u32)> = self
                .faces
                .iter()
                .zip(&self.face_order)
                .map(|(&id, &face)| {
                    let rank = u32::try_from(ranks[face as usize]).unwrap_or(0);
                    (rank.wrapping_sub(1), id)
                })
                .collect();
            drawn.sort_unstable();
            if !drawn.is_sorted_by_key(|(_, id)| *id) {
                mesh.draw_order = drawn.into_iter().map(|(_, id)| id).collect();
            }
        }
        if let Some(normals) = polymesh
            .attributes
            .values::<Vec3>(rikka_polymesh::CUSTOM_NORMAL, Domain::Corner)
        {
            mesh.normals = self.picked(Domain::Corner, normals);
        }
        if let Some(codes) = polymesh.attributes.values::<i32>(SKINNING, Domain::Point)
            && codes.iter().any(|&code| code != 0)
        {
            mesh.skinning = self
                .point_order
                .iter()
                .map(|&point| u8::try_from(codes[point as usize]).unwrap_or(0))
                .collect();
        }
        if let Some(scales) = polymesh
            .attributes
            .values::<f32>(OUTLINE_SCALE, Domain::Point)
            && scales.iter().any(|&scale| scale != 1.0)
        {
            mesh.outline_scale = self.picked(Domain::Point, scales);
        }
        let columns = SPHERICAL.map(|name| polymesh.attributes.values::<Vec3>(name, Domain::Point));
        if let [Some(centers), Some(first), Some(second)] = columns {
            let rows: Vec<usize> = (0..self.points.len())
                .filter(|&row| mesh.skinning.get(row).copied() == Some(Skinning::Spherical as u8))
                .collect();
            let column = |values: &[Vec3]| {
                rows.iter()
                    .map(|&row| values[self.point_order[row] as usize])
                    .collect()
            };
            mesh.spherical = Spherical {
                points: rows.iter().map(|&row| self.points[row]).collect(),
                centers: column(centers),
                first_radii: column(first),
                second_radii: column(second),
            };
        } else if mesh.skinning.contains(&(Skinning::Spherical as u8)) {
            mesh.skinning = Array::new();
        }
    }

    fn layers(&self, mesh: &mut Mesh) {
        let polymesh = self.polymesh;
        let original = self.original;
        let mut keys = KeyMaker::with_taken(original.uv_maps.iter().map(|map| &map.key));
        for name in &polymesh.uv_maps.names {
            let Some(values) = polymesh.uv_map(name) else {
                continue;
            };
            let pins = polymesh
                .uv_pins(name)
                .filter(|pins| pins.contains(&true))
                .map(|pins| pins.iter().copied().map(u8::from).collect::<Vec<u8>>())
                .map_or_else(Array::new, |pins| self.picked(Domain::Corner, &pins));
            let (key, name) = match original.uv_map(name) {
                Some(map) => (map.key.clone(), map.name.clone()),
                None => (keys.make(name, "uv"), name.clone()),
            };
            mesh.uv_maps.push(UvMap {
                key,
                name,
                values: self.picked(Domain::Corner, values),
                pins,
            });
        }
        let mut keys = KeyMaker::with_taken(original.colors.iter().map(|layer| &layer.key));
        for name in &polymesh.color_attributes.names {
            let Some(layer) = polymesh.color_attribute(name) else {
                continue;
            };
            let Some(values) = layer.typed::<glam::Vec4>() else {
                continue;
            };
            let known = original
                .colors
                .iter()
                .find(|known| known.key.as_str() == name);
            let (key, name) = match known {
                Some(known) => (known.key.clone(), known.name.clone()),
                None => (keys.make(name, "color"), name.clone()),
            };
            mesh.colors.push(ColorLayer {
                key,
                name,
                on: kind(layer.domain),
                values: self.picked(layer.domain, values),
            });
        }
        let masked = polymesh.attributes.iter().filter_map(|layer| {
            let key = Key::new(layer.name.strip_prefix(REGION_PREFIX)?).ok()?;
            Some((key, self.listed_faces(layer.typed::<bool>()?)))
        });
        mesh.regions = original
            .regions
            .keys()
            .map(|key| (key.clone(), Array::new()))
            .chain(masked)
            .map(|(key, faces)| {
                let name = original
                    .regions
                    .get(&key)
                    .map_or_else(|| key.to_string(), |region| region.name.clone());
                (key, Region { name, faces })
            })
            .collect();
    }

    fn free_attributes(&self) -> Vec<(Key, String, &'a Layer)> {
        let original = self.original;
        let mut keys = KeyMaker::with_taken(original.attributes.keys());
        self.polymesh
            .attributes
            .iter()
            .filter(|layer| {
                !layer.name.starts_with('.')
                    && !self.polymesh.uv_maps.contains(&layer.name)
                    && !self.polymesh.color_attributes.contains(&layer.name)
                    && ![
                        MATERIAL_INDEX,
                        SHARP_FACE,
                        SHARP_EDGE,
                        UV_SEAM,
                        rikka_polymesh::CUSTOM_NORMAL,
                    ]
                    .contains(&layer.name.as_str())
            })
            .map(|layer| {
                let known = original
                    .attributes
                    .iter()
                    .find(|(key, known)| original.attribute_name(key, known) == layer.name);
                match known {
                    Some((key, known)) => (key.clone(), known.name.clone(), layer),
                    None => (
                        keys.make(&layer.name, "attribute"),
                        layer.name.clone(),
                        layer,
                    ),
                }
            })
            .collect()
    }

    fn edges(&self, mesh: &mut Mesh, ranks: &[u32]) {
        let polymesh = self.polymesh;
        let free = self.free_attributes();
        let on_edges: Vec<&Layer> = free
            .iter()
            .filter(|(_, _, layer)| layer.domain == Domain::Edge)
            .map(|(_, _, layer)| *layer)
            .collect();
        let seams = polymesh.uv_seams();
        let sharp = polymesh.sharp_edges();
        let marked = |mask: Option<&[bool]>, edge: usize| mask.is_some_and(|mask| mask[edge]);
        let loose = polymesh.loose_edges();
        let known: FxHashSet<[u32; 2]> = match on_edges.is_empty() {
            true => FxHashSet::default(),
            false => self.original.edges.iter().copied().collect(),
        };
        let mut rows: Vec<([u32; 2], u8, usize)> = (0..polymesh.edge_count())
            .filter_map(|edge| {
                let [a, b] =
                    polymesh.edges[edge].map(|point| self.points[ranks[point as usize] as usize]);
                let pair = [a.min(b), a.max(b)];
                let flags = EdgeFlags::default()
                    .with(EdgeFlags::SEAM, marked(seams, edge))
                    .with(EdgeFlags::SHARP, marked(sharp, edge));
                let says_something = flags != EdgeFlags::default()
                    || loose[edge]
                    || known.contains(&pair)
                    || on_edges.iter().any(|layer| is_set(&layer.values, edge));
                (says_something && a != b).then_some((pair, flags.bits(), edge))
            })
            .collect();
        rows.sort_unstable();
        rows.dedup_by_key(|(pair, _, _)| *pair);
        mesh.edges = rows.iter().map(|(pair, _, _)| *pair).collect();
        mesh.edge_flags = rows.iter().map(|(_, flags, _)| *flags).collect();
        let edge_order: Vec<u32> = rows.iter().map(|(_, _, edge)| *edge as u32).collect();
        for (key, name, layer) in free {
            let order = match layer.domain {
                Domain::Edge => &edge_order,
                on => self.order(on),
            };
            if let Some(values) = picked_values(&layer.values, order) {
                let attribute = Attribute {
                    name,
                    on: kind(layer.domain),
                    values,
                };
                mesh.attributes.insert(key, attribute);
            }
        }
    }

    fn weights(&self, mesh: &mut Mesh) {
        let groups = &self.polymesh.vertex_groups;
        let known = self.original.weights.as_ref();
        if known.is_none() && !groups.has_weights() {
            return;
        }
        let named: Vec<Option<ElementRef>> = groups
            .groups
            .iter()
            .map(|group| group.name.parse().ok())
            .collect();
        let mut joints: Vec<ElementRef> = known
            .map(|weights| weights.joints.clone())
            .unwrap_or_default();
        joints.retain(|joint| named.iter().flatten().any(|named| named == joint));
        for joint in named.iter().flatten() {
            if !joints.contains(joint) {
                joints.push(joint.clone());
            }
        }
        let places: Vec<Option<u16>> = named
            .iter()
            .map(|named| {
                let place = joints
                    .iter()
                    .position(|joint| Some(joint) == named.as_ref())?;
                u16::try_from(place).ok()
            })
            .collect();
        let rows = self.point_order.iter().map(|&point| {
            groups
                .weights
                .get(point as usize)
                .unwrap_or_default()
                .iter()
                .filter_map(|influence| {
                    Some((
                        places.get(influence.group as usize).copied()??,
                        influence.weight,
                    ))
                })
                .collect()
        });
        mesh.weights = Some(Weights::from_rows(joints, rows));
    }

    fn morphs(&self, mesh: &mut Mesh) {
        let keys = &self.polymesh.shape_keys;
        let Some(basis) = keys.basis() else {
            return;
        };
        let corners: FxHashSet<CornerId> = match self.original.morphs.is_empty() {
            true => FxHashSet::default(),
            false => mesh.corner_ids().into_iter().collect(),
        };
        let mut made = KeyMaker::with_taken(self.original.morphs.iter().map(|morph| &morph.key));
        let mut places: FxHashMap<&str, usize> = FxHashMap::default();
        for (index, key) in keys.keys.iter().enumerate().skip(1) {
            let reference = keys.reference(index).unwrap_or(basis);
            let between = key
                .name
                .split_once(BETWEEN)
                .and_then(|(morph, between)| Some((*places.get(morph)?, Key::new(between).ok()?)));
            if let Some((place, name)) = between {
                let morph = &mut mesh.morphs[place];
                let known = self
                    .original
                    .morph(morph.key.as_str())
                    .and_then(|morph| morph.between.get(&name));
                let shape = self.shape(known.map(|known| &known.shape), key, reference, &corners);
                let weight = known.map_or(0.5, |known| known.weight);
                morph.between.insert(name, InBetween { weight, shape });
                continue;
            }
            let known = self.original.morph(&key.name);
            let shape = self.shape(known.map(|known| &known.shape), key, reference, &corners);
            places.insert(&key.name, mesh.morphs.len());
            mesh.morphs.push(match known {
                Some(known) => Morph {
                    default: key.value,
                    min: key.min,
                    max: key.max,
                    shape,
                    between: BTreeMap::new(),
                    ..known.clone()
                },
                None => Morph {
                    default: key.value,
                    min: key.min.min(key.value),
                    max: key.max.max(key.value),
                    shape,
                    ..Morph::new(made.make(&key.name, "morph"), key.name.clone())
                },
            });
        }
    }

    fn shape(
        &self,
        known: Option<&MorphShape>,
        key: &ShapeKey,
        reference: &ShapeKey,
        corners: &FxHashSet<CornerId>,
    ) -> MorphShape {
        let original = self.original;
        let mut points = Vec::new();
        let mut positions = Vec::new();
        for (&id, &place) in self.points.iter().zip(&self.point_order) {
            let (base, moved) = (
                reference.positions[place as usize],
                key.positions[place as usize],
            );
            let before = known.and_then(|known| {
                let base = original.positions[original.point_index(id)?];
                let delta = known.points.binary_search(&id).ok();
                Some((base, delta.map(|row| known.positions[row])))
            });
            let delta = match before {
                Some((old_base, old_delta))
                    if bits(old_base) == bits(base)
                        && bits(old_base + old_delta.unwrap_or(Vec3::ZERO)) == bits(moved) =>
                {
                    old_delta
                }
                _ => Some(moved - base).filter(|delta| *delta != Vec3::ZERO),
            };
            if let Some(delta) = delta {
                points.push(id);
                positions.push(delta);
            }
        }
        let known = known.cloned().unwrap_or_default();
        let has_uv = |key: &Key| self.polymesh.uv_maps.contains(key.as_str());
        let has_color = |key: &Key| self.polymesh.color_attributes.contains(key.as_str());
        MorphShape {
            points: Array::from(points),
            positions: Array::from(positions),
            normals: remaining(known.normals, corners),
            uvs: known
                .uvs
                .into_iter()
                .filter(|(key, _)| has_uv(key))
                .map(|(key, deltas)| (key, remaining(deltas, corners)))
                .collect(),
            colors: known
                .colors
                .into_iter()
                .filter(|(key, _)| has_color(key))
                .map(|(key, deltas)| {
                    let deltas = match deltas {
                        ColorDeltas::Points { points, values } => {
                            let (points, values) = points
                                .iter()
                                .copied()
                                .zip(values.iter().copied())
                                .filter(|(id, _)| self.points.binary_search(id).is_ok())
                                .unzip::<u32, glam::Vec4, Vec<_>, Vec<_>>();
                            ColorDeltas::Points {
                                points: Array::from(points),
                                values: Array::from(values),
                            }
                        }
                        ColorDeltas::Corners(deltas) => {
                            ColorDeltas::Corners(remaining(deltas, corners))
                        }
                    };
                    (key, deltas)
                })
                .collect(),
        }
    }
}

fn remaining<T: Element>(
    deltas: CornerDeltas<T>,
    corners: &FxHashSet<CornerId>,
) -> CornerDeltas<T> {
    if deltas.corners.iter().all(|corner| corners.contains(corner)) {
        return deltas;
    }
    let (corners, values) = deltas
        .corners
        .iter()
        .copied()
        .zip(deltas.values.iter().copied())
        .filter(|(corner, _)| corners.contains(corner))
        .unzip::<CornerId, T, Vec<_>, Vec<_>>();
    CornerDeltas {
        corners: Array::from(corners),
        values: Array::from(values),
    }
}

fn is_set(values: &Values, index: usize) -> bool {
    match values {
        Values::Bool(values) => values[index],
        Values::Int(values) => values[index] != 0,
        Values::Float(values) => values[index] != 0.0,
        Values::Vec2(values) => values[index] != glam::Vec2::ZERO,
        Values::Vec3(values) => values[index] != Vec3::ZERO,
        Values::Color(values) => values[index] != glam::Vec4::ONE,
        Values::Id(_) => false,
    }
}

fn picked_values(values: &Values, order: &[u32]) -> Option<AttributeValues> {
    fn pick<T: Copy, U: Element>(
        values: &[T],
        order: &[u32],
        convert: impl Fn(T) -> U,
    ) -> Array<U> {
        order
            .iter()
            .map(|&index| convert(values[index as usize]))
            .collect()
    }
    Some(match values {
        Values::Bool(values) => AttributeValues::Bool(pick(values, order, u8::from)),
        Values::Int(values) => AttributeValues::Integer(pick(values, order, |value| value)),
        Values::Float(values) => AttributeValues::Float(pick(values, order, |value| value)),
        Values::Vec2(values) => AttributeValues::Float2(pick(values, order, |value| value)),
        Values::Vec3(values) => AttributeValues::Float3(pick(values, order, |value| value)),
        Values::Color(values) => AttributeValues::Color(pick(values, order, |value| value)),
        Values::Id(_) => return None,
    })
}
