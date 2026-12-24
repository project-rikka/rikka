use std::collections::BTreeMap;

use bytemuck::cast_slice;
use glam::Vec3;
use rustc_hash::FxHashMap;

use super::apply::PatchError;
use super::{ColumnChange, MeshChange, Row, RowChange, RowKey};
use crate::array::{Array, Element};
use crate::digest::{Digest, Lineage};
use crate::document::MeshPlace;
use crate::key::Key;
use crate::mesh::{
    ArrayReader, AttributeValues, ColorDeltas, CornerDeltas, CornerId, ElementKind, Mesh,
    MeshHeader, MorphShape, StoredArray,
};
use crate::reference::{ElementRef, PartRef};

const FIRST_DRAWN: u32 = 0;

#[derive(Clone, Debug)]
struct Column {
    on: ElementKind,
    keys: Vec<RowKey>,
    offsets: Vec<u32>,
    data: Vec<u32>,
}

impl Column {
    fn new(on: ElementKind) -> Column {
        Column {
            on,
            keys: Vec::new(),
            offsets: vec![0],
            data: Vec::new(),
        }
    }

    fn push(&mut self, key: RowKey, row: impl IntoIterator<Item = u32>) {
        self.keys.push(key);
        self.data.extend(row);
        self.offsets.push(self.data.len() as u32);
    }

    fn row(&self, index: usize) -> &[u32] {
        &self.data[self.offsets[index] as usize..self.offsets[index + 1] as usize]
    }

    fn len(&self) -> usize {
        self.keys.len()
    }

    fn compare(&self, after: &Column) -> Vec<RowChange> {
        let row = |column: &Column, index: usize| Some(Row::from_slice(column.row(index)));
        let mut rows = Vec::new();
        let (mut one, mut other) = (0, 0);
        while one < self.len() || other < after.len() {
            let (old, new) = (self.keys.get(one), after.keys.get(other));
            let change = match (old, new) {
                (Some(old), Some(new)) if old == new => {
                    let is_same = self.row(one) == after.row(other);
                    let change = (!is_same).then(|| RowChange {
                        key: *old,
                        before: row(self, one),
                        after: row(after, other),
                    });
                    one += 1;
                    other += 1;
                    change
                }
                (Some(old), new) if new.is_none_or(|new| old < new) => {
                    one += 1;
                    Some(RowChange {
                        key: *old,
                        before: row(self, one - 1),
                        after: None,
                    })
                }
                (_, Some(new)) => {
                    other += 1;
                    Some(RowChange {
                        key: *new,
                        before: None,
                        after: row(after, other - 1),
                    })
                }
                (_, None) => None,
            };
            rows.extend(change);
        }
        rows
    }

    fn apply(&self, rows: &[RowChange]) -> Result<Column, RowKey> {
        let mut result = Column::new(self.on);
        let mut held = 0;
        for change in rows {
            while held < self.len() && self.keys[held] < change.key {
                result.push(self.keys[held], self.row(held).iter().copied());
                held += 1;
            }
            let present = (self.keys.get(held) == Some(&change.key)).then(|| self.row(held));
            if present != change.before.as_deref() {
                return Err(change.key);
            }
            held += usize::from(present.is_some());
            if let Some(after) = &change.after {
                result.push(change.key, after.iter().copied());
            }
        }
        for index in held..self.len() {
            result.push(self.keys[index], self.row(index).iter().copied());
        }
        Ok(result)
    }
}

type Columns = BTreeMap<String, Column>;

fn point(id: u32) -> RowKey {
    [id, 0, 0]
}

struct Tabulated<'a> {
    mesh: &'a Mesh,
    corners: Vec<CornerId>,
    columns: Columns,
}

impl Tabulated<'_> {
    fn keys(&self, on: ElementKind) -> Vec<RowKey> {
        match on {
            ElementKind::Point => self.mesh.points.iter().map(|&id| point(id)).collect(),
            ElementKind::Face => self.mesh.faces.iter().map(|&id| point(id)).collect(),
            ElementKind::Edge => self.mesh.edges.iter().map(|&[a, b]| [a, b, 0]).collect(),
            ElementKind::Corner => self.corners.clone(),
        }
    }

    fn sort(&mut self, name: String, on: ElementKind, mut rows: Vec<(RowKey, Row)>) {
        rows.sort_unstable_by_key(|(key, _)| *key);
        let mut column = Column::new(on);
        for (key, row) in rows {
            column.push(key, row);
        }
        if column.len() > 0 {
            self.columns.insert(name, column);
        }
    }

    fn dense<T: Element>(&mut self, name: impl Into<String>, on: ElementKind, array: &Array<T>) {
        if array.is_empty() {
            return;
        }
        let rows = self
            .keys(on)
            .into_iter()
            .zip(array.iter().map(words))
            .collect();
        self.sort(name.into(), on, rows);
    }

    fn sparse<T: Element>(&mut self, name: &str, on: ElementKind, array: &Array<T>, default: T) {
        let rows = self
            .keys(on)
            .into_iter()
            .zip(array.iter())
            .filter(|(_, value)| **value != default)
            .map(|(key, value)| (key, words(value)))
            .collect();
        self.sort(name.to_owned(), on, rows);
    }

    fn members(&mut self, name: String, on: ElementKind, ids: &[u32]) {
        let rows = ids.iter().map(|&id| (point(id), Row::new())).collect();
        self.sort(name, on, rows);
    }

    fn listed<T: Element>(&mut self, name: String, ids: &[u32], values: &Array<T>) {
        let rows = ids
            .iter()
            .zip(values.iter())
            .map(|(&id, value)| (point(id), words(value)))
            .collect();
        self.sort(name, ElementKind::Point, rows);
    }

    fn deltas<T: Element>(&mut self, name: String, deltas: &CornerDeltas<T>) {
        let rows = deltas
            .corners
            .iter()
            .zip(deltas.values.iter())
            .map(|(&corner, value)| (corner, words(value)))
            .collect();
        self.sort(name, ElementKind::Corner, rows);
    }

    fn shape(&mut self, folder: &str, shape: &MorphShape) {
        self.listed(
            format!("{folder}/positions"),
            &shape.points,
            &shape.positions,
        );
        self.deltas(format!("{folder}/normals"), &shape.normals);
        for (key, deltas) in &shape.uvs {
            self.deltas(format!("{folder}/uv/{key}"), deltas);
        }
        for (key, deltas) in &shape.colors {
            let name = format!("{folder}/colors/{key}");
            match deltas {
                ColorDeltas::Points { points, values } => self.listed(name, points, values),
                ColorDeltas::Corners(deltas) => self.deltas(name, deltas),
            }
        }
    }
}

fn words<T: Element>(value: &T) -> Row {
    let bytes: &[u8] = bytemuck::bytes_of(value);
    bytes
        .chunks(size_of::<u32>())
        .map(|chunk| {
            let mut word = [0; size_of::<u32>()];
            word[..chunk.len()].copy_from_slice(chunk);
            u32::from_le_bytes(word)
        })
        .collect()
}

fn tabulate(mesh: &Mesh, joints: &[ElementRef]) -> Columns {
    use ElementKind::{Corner, Edge, Face, Point};
    let mut table = Tabulated {
        mesh,
        corners: mesh.corner_ids(),
        columns: Columns::new(),
    };
    table.dense("positions", Point, &mesh.positions);
    let faces = (0..mesh.face_count())
        .map(|face| {
            let row = mesh.corners[mesh.face_corners(face)]
                .iter()
                .map(|&corner| mesh.points[corner as usize])
                .collect();
            (point(mesh.faces[face]), row)
        })
        .collect();
    table.sort("faces".to_owned(), Face, faces);
    let drawn = std::iter::once(&FIRST_DRAWN)
        .chain(mesh.draw_order.iter())
        .zip(mesh.draw_order.iter())
        .map(|(&previous, &face)| (point(face), Row::from_slice(&[previous])))
        .collect();
    table.sort("draw-order".to_owned(), Face, drawn);
    table.sparse("face-materials", Face, &mesh.face_materials, 0);
    table.members("flat-faces".to_owned(), Face, &mesh.flat_faces);
    table.dense("edges", Edge, &mesh.edge_flags);
    table.dense("normals", Corner, &mesh.normals);
    for map in &mesh.uv_maps {
        table.dense(format!("uv/{}", map.key), Corner, &map.values);
        table.sparse(&format!("uv-pins/{}", map.key), Corner, &map.pins, 0);
    }
    for layer in &mesh.colors {
        table.dense(format!("colors/{}", layer.key), layer.on, &layer.values);
    }
    if let Some(weights) = &mesh.weights {
        let places: Vec<u32> = weights
            .joints
            .iter()
            .map(|joint| joints.binary_search(joint).unwrap_or(usize::MAX) as u32)
            .collect();
        let rows = (0..mesh.point_count())
            .map(|index| {
                let mut row: Vec<[u32; 2]> = weights
                    .row(index)
                    .map(|(joint, weight)| [places[joint as usize], weight.to_bits()])
                    .collect();
                row.sort_unstable();
                (
                    point(mesh.points[index]),
                    Row::from_slice(row.as_flattened()),
                )
            })
            .filter(|(_, row)| !row.is_empty())
            .collect();
        table.sort("weights".to_owned(), Point, rows);
    }
    table.sparse("skinning", Point, &mesh.skinning, 0);
    let spherical = &mesh.spherical;
    let rows = (0..spherical.points.len())
        .map(|row| {
            let values = [
                spherical.centers[row],
                spherical.first_radii[row],
                spherical.second_radii[row],
            ];
            let row_words = values.iter().flat_map(words).collect();
            (point(spherical.points[row]), row_words)
        })
        .collect();
    table.sort("spherical".to_owned(), Point, rows);
    table.sparse("outline-scale", Point, &mesh.outline_scale, 1.0);
    for (key, attribute) in &mesh.attributes {
        let name = format!("attributes/{key}");
        let on = attribute.on;
        match &attribute.values {
            AttributeValues::Bool(values) => table.dense(name, on, values),
            AttributeValues::Integer(values) => table.dense(name, on, values),
            AttributeValues::Float(values) => table.dense(name, on, values),
            AttributeValues::Float2(values) => table.dense(name, on, values),
            AttributeValues::Float3(values) => table.dense(name, on, values),
            AttributeValues::Color(values) => table.dense(name, on, values),
        }
    }
    for (key, region) in &mesh.regions {
        table.members(format!("regions/{key}"), Face, &region.faces);
    }
    for morph in &mesh.morphs {
        let folder = format!("morphs/{}", morph.key);
        table.shape(&folder, &morph.shape);
        for (key, between) in &morph.between {
            table.shape(&format!("{folder}/between/{key}"), &between.shape);
        }
    }
    table.columns
}

fn all_joints<'a>(meshes: impl IntoIterator<Item = &'a [ElementRef]>) -> Vec<ElementRef> {
    let mut joints: Vec<ElementRef> = meshes.into_iter().flatten().cloned().collect();
    joints.sort_unstable();
    joints.dedup();
    joints
}

fn joints_of(mesh: &Mesh) -> &[ElementRef] {
    mesh.weights
        .as_ref()
        .map_or(&[], |weights| weights.joints.as_slice())
}

fn drop_equal<T: PartialEq + Default>(one: &mut T, other: &mut T) {
    if one == other {
        *one = T::default();
        *other = T::default();
    }
}

fn drop_listed<T: PartialEq>(one: &mut Vec<T>, other: &mut Vec<T>) {
    let kept = one.iter().map(|held| !other.contains(held));
    let kept: Vec<bool> = kept.collect();
    other.retain(|held| !one.contains(held));
    let mut kept = kept.into_iter();
    one.retain(|_| kept.next().unwrap_or(true));
}

fn drop_keyed<T: PartialEq>(one: &mut BTreeMap<Key, T>, other: &mut BTreeMap<Key, T>) {
    let shared: Vec<Key> = one
        .iter()
        .filter(|(key, held)| other.get(*key) == Some(*held))
        .map(|(key, _)| key.clone())
        .collect();
    for key in &shared {
        one.remove(key);
        other.remove(key);
    }
}

fn without_shared(before: &Mesh, after: &Mesh) -> (Mesh, Mesh) {
    let (mut old, mut new) = (before.clone(), after.clone());
    let has_same_elements = old.points == new.points
        && old.faces == new.faces
        && old.face_offsets == new.face_offsets
        && old.corners == new.corners
        && old.edges == new.edges;
    if has_same_elements {
        drop_equal(&mut old.positions, &mut new.positions);
        drop_equal(&mut old.draw_order, &mut new.draw_order);
        drop_equal(&mut old.face_materials, &mut new.face_materials);
        drop_equal(&mut old.flat_faces, &mut new.flat_faces);
        drop_equal(&mut old.edge_flags, &mut new.edge_flags);
        drop_equal(&mut old.normals, &mut new.normals);
        drop_listed(&mut old.uv_maps, &mut new.uv_maps);
        drop_listed(&mut old.colors, &mut new.colors);
        drop_equal(&mut old.weights, &mut new.weights);
        drop_equal(&mut old.skinning, &mut new.skinning);
        drop_equal(&mut old.spherical, &mut new.spherical);
        drop_equal(&mut old.outline_scale, &mut new.outline_scale);
        drop_keyed(&mut old.attributes, &mut new.attributes);
        drop_keyed(&mut old.regions, &mut new.regions);
        drop_listed(&mut old.morphs, &mut new.morphs);
    }
    (old, new)
}

pub(super) fn compare(
    (part, at): &(PartRef, MeshPlace),
    before: &Mesh,
    after: &Mesh,
) -> Option<MeshChange> {
    let joints = all_joints([joints_of(before), joints_of(after)]);
    let (old, new) = without_shared(before, after);
    let (old, new) = (tabulate(&old, &joints), tabulate(&new, &joints));
    let mut names: Vec<&String> = old.keys().chain(new.keys()).collect();
    names.sort_unstable();
    names.dedup();
    let columns: Vec<ColumnChange> = names
        .into_iter()
        .filter_map(|name| {
            let on = old.get(name).or_else(|| new.get(name))?.on;
            let blank = Column::new(on);
            let rows = old
                .get(name)
                .unwrap_or(&blank)
                .compare(new.get(name).unwrap_or(&blank));
            (!rows.is_empty()).then(|| ColumnChange {
                column: name.clone(),
                on,
                rows,
            })
        })
        .collect();
    let next_point_id = [before.next_point_id, after.next_point_id];
    let next_face_id = [before.next_face_id, after.next_face_id];
    let is_same = columns.is_empty()
        && next_point_id[0] == next_point_id[1]
        && next_face_id[0] == next_face_id[1];
    (!is_same).then(|| MeshChange {
        part: part.clone(),
        mesh: at.clone(),
        rebuilt: before.lineage != after.lineage,
        next_point_id,
        next_face_id,
        joints,
        columns,
    })
}

pub(super) fn patched(
    mesh: Option<&Mesh>,
    header: MeshHeader,
    change: Option<&MeshChange>,
    place: &str,
) -> Result<Mesh, PatchError> {
    let incomplete = |reason: String| PatchError::Incomplete {
        place: place.to_owned(),
        reason,
    };
    let known = mesh.map(joints_of).unwrap_or_default();
    let changed = change
        .map(|change| change.joints.as_slice())
        .unwrap_or_default();
    let joints = all_joints([known, changed]);
    let mut columns = mesh.map(|mesh| tabulate(mesh, &joints)).unwrap_or_default();
    let mut next = mesh.map_or([0, 0], |mesh| [mesh.next_point_id, mesh.next_face_id]);
    if let Some(change) = change {
        let places: Vec<u32> = change
            .joints
            .iter()
            .map(|joint| joints.binary_search(joint).unwrap_or(usize::MAX) as u32)
            .collect();
        for column in &change.columns {
            let rows;
            let rows = match column.column == "weights" {
                true => {
                    rows = replaced_joints(&column.rows, &places);
                    &rows
                }
                false => &column.rows,
            };
            let blank = Column::new(column.on);
            let held = columns.get(&column.column).unwrap_or(&blank);
            let result = held.apply(rows).map_err(|key| PatchError::Conflict {
                place: format!("{place} {} {key:?}", column.column),
            })?;
            match result.len() {
                0 => columns.remove(&column.column),
                _ => columns.insert(column.column.clone(), result),
            };
        }
        for (held, [before, after]) in next
            .iter_mut()
            .zip([change.next_point_id, change.next_face_id])
        {
            *held = match *held == before {
                true => after,
                false => (*held).max(after),
            };
        }
    }
    assembled(columns, &joints, header, next).map_err(incomplete)
}

fn replaced_joints(rows: &[RowChange], places: &[u32]) -> Vec<RowChange> {
    let replaced = |row: &Row| -> Row {
        let mut pairs: Vec<[u32; 2]> = row
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&[joint, weight]| {
                let place = places.get(joint as usize).copied().unwrap_or(u32::MAX);
                [place, weight]
            })
            .collect();
        pairs.sort_unstable();
        Row::from_vec(pairs.into_flattened())
    };
    rows.iter()
        .map(|row| RowChange {
            key: row.key,
            before: row.before.as_ref().map(replaced),
            after: row.after.as_ref().map(replaced),
        })
        .collect()
}

type Arrays = FxHashMap<String, (Vec<u8>, u32)>;

struct Assembled<'a> {
    arrays: &'a Arrays,
}

impl ArrayReader for Assembled<'_> {
    type Error = String;

    fn read<T: Element>(&mut self, name: &str, count: u32) -> Result<Array<T>, String> {
        if count == 0 {
            return Ok(Array::new());
        }
        self.arrays
            .get(name)
            .filter(|(bytes, _)| bytes.len() as u64 == u64::from(count) * size_of::<T>() as u64)
            .and_then(|(bytes, _)| Array::from_bytes(bytes, Digest::from_bytes(bytes)))
            .ok_or_else(|| name.to_owned())
    }

    fn mismatch(&self) -> String {
        "the header".to_owned()
    }
}

struct Assembly<'a> {
    columns: Columns,
    joints: &'a [ElementRef],
    header: &'a MeshHeader,
    arrays: Arrays,
}

type Assembling<T = ()> = Result<T, String>;

impl Assembly<'_> {
    fn put<T: Element>(&mut self, name: impl Into<String>, values: Vec<T>) {
        if !values.is_empty() {
            let array = Array::from(values);
            let entry = (StoredArray::bytes(&array).to_vec(), array.len() as u32);
            self.arrays.insert(name.into(), entry);
        }
    }

    fn ids(column: &Column) -> Vec<u32> {
        column.keys.iter().map(|key| key[0]).collect()
    }

    fn narrow<const N: usize>(&mut self, name: String, column: &Column) -> Assembling {
        let bytes: Vec<u8> = column
            .data
            .iter()
            .flat_map(|word| word.to_le_bytes().into_iter().take(N))
            .collect();
        let count = column.len() as u32;
        if column.data.len() != column.len() {
            return Err(format!("{name} has rows of the wrong length"));
        }
        self.arrays.insert(name, (bytes, count));
        Ok(())
    }

    fn wide(&mut self, name: String, column: &Column) {
        let bytes = cast_slice(&column.data).to_vec();
        self.arrays.insert(name, (bytes, column.len() as u32));
    }

    fn finish(mut self) -> Assembling<Arrays> {
        let columns = std::mem::take(&mut self.columns);
        let blank = Column::new(ElementKind::Point);
        let positions = columns.get("positions").unwrap_or(&blank);
        let faces = columns.get("faces").unwrap_or(&blank);
        let points = Self::ids(positions);
        let face_ids = Self::ids(faces);
        let mut offsets = vec![0u32];
        let mut corners = Vec::with_capacity(faces.data.len());
        let mut corner_ids: Vec<CornerId> = Vec::with_capacity(faces.data.len());
        for (row, &face) in face_ids.iter().enumerate() {
            let held = faces.row(row);
            for (at, &id) in held.iter().enumerate() {
                let place = points
                    .binary_search(&id)
                    .map_err(|_| format!("face {face} needs point {id}, which is gone"))?;
                corners.push(place as u32);
                let before = held[..at].iter().filter(|&&other| other == id).count();
                corner_ids.push([face, id, before as u32]);
            }
            offsets.push(corners.len() as u32);
        }
        let edges = columns.get("edges").map(|edges| edges.keys.clone());
        let expected = Expected {
            points: positions.keys.clone(),
            faces: faces.keys.clone(),
            edges: edges.unwrap_or_default(),
            corners: corner_ids,
        };
        self.wide("positions".to_owned(), positions);
        if points.is_empty() {
            self.arrays.remove("positions");
        }
        for (name, column) in &columns {
            self.column(name, column, &expected)?;
        }
        self.weights(columns.get("weights"), &points)?;
        self.put("points", points);
        if !face_ids.is_empty() {
            self.put("face-offsets", offsets);
        }
        self.put("faces", face_ids);
        self.put("corners", corners);
        Ok(self.arrays)
    }

    fn column(&mut self, name: &str, column: &Column, expected: &Expected) -> Assembling {
        match name {
            "positions" | "faces" | "weights" => {}
            "draw-order" => {
                let order = drawn(column, &expected.faces)?;
                self.put(name, order);
            }
            "face-materials" => {
                let filled = expected.filled(name, column, 0)?;
                self.narrow::<2>(name.to_owned(), &filled)?;
            }
            "skinning" => {
                let filled = expected.filled(name, column, 0)?;
                self.narrow::<1>(name.to_owned(), &filled)?;
            }
            "outline-scale" => {
                let filled = expected.filled(name, column, 1f32.to_bits())?;
                self.wide(name.to_owned(), &filled);
            }
            "flat-faces" => {
                expected.contains(name, column)?;
                self.put(name, Self::ids(column));
            }
            "edges" => {
                let pairs = column.keys.iter().map(|&[a, b, _]| [a, b]).collect();
                self.put("edges", pairs);
                self.narrow::<1>("edge-flags".to_owned(), column)?;
            }
            "spherical" => {
                expected.contains(name, column)?;
                self.put("spherical/points", Self::ids(column));
                let vectors: Vec<Vec3> = column
                    .data
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .map(|bits| Vec3::from_array(bits.map(f32::from_bits)))
                    .collect();
                for (at, part) in ["centers", "first-radii", "second-radii"]
                    .iter()
                    .enumerate()
                {
                    let values = vectors.iter().skip(at).step_by(3).copied().collect();
                    self.put(format!("spherical/{part}"), values);
                }
            }
            _ if name.starts_with("uv-pins/") => {
                let filled = expected.filled(name, column, 0)?;
                self.narrow::<1>(name.to_owned(), &filled)?;
            }
            _ if name.starts_with("regions/") => {
                expected.contains(name, column)?;
                self.put(name, Self::ids(column));
            }
            _ if name.starts_with("morphs/") => {
                expected.contains(name, column)?;
                self.morph(name, column);
            }
            _ => {
                let arranged = expected.arranged(name, column)?;
                match self.header.is_bool(name) {
                    true => self.narrow::<1>(name.to_owned(), &arranged)?,
                    false => self.wide(name.to_owned(), &arranged),
                }
            }
        }
        Ok(())
    }

    fn morph(&mut self, name: &str, column: &Column) {
        if let Some(folder) = name.strip_suffix("/positions") {
            self.put(format!("{folder}/points"), Self::ids(column));
            return self.wide(name.to_owned(), column);
        }
        match column.on {
            ElementKind::Corner => self.put(format!("{name}/corners"), column.keys.clone()),
            _ => self.put(format!("{name}/points"), Self::ids(column)),
        }
        self.wide(format!("{name}/values"), column);
    }

    fn weights(&mut self, column: Option<&Column>, points: &[u32]) -> Assembling {
        if !self.header.has_weights() {
            return match column {
                Some(_) => Err("weights remain without joints".to_owned()),
                None => Ok(()),
            };
        }
        let places: Vec<Option<u16>> = self
            .joints
            .iter()
            .map(|joint| {
                let place = self.header.joints().iter().position(|held| held == joint)?;
                u16::try_from(place).ok()
            })
            .collect();
        let blank = Column::new(ElementKind::Point);
        let column = column.unwrap_or(&blank);
        let mut offsets = vec![0u32];
        let mut bones: Vec<u16> = Vec::new();
        let mut values: Vec<f32> = Vec::new();
        let mut held = 0;
        for &id in points {
            if column.keys.get(held) == Some(&point(id)) {
                let mut row: Vec<(u16, f32)> = Vec::new();
                for &[joint, weight] in column.row(held).as_chunks::<2>().0 {
                    let place = places
                        .get(joint as usize)
                        .copied()
                        .flatten()
                        .ok_or_else(|| format!("point {id} is held by a joint that is gone"))?;
                    row.push((place, f32::from_bits(weight)));
                }
                row.sort_unstable_by_key(|(joint, _)| *joint);
                bones.extend(row.iter().map(|(joint, _)| *joint));
                values.extend(row.iter().map(|(_, weight)| *weight));
                held += 1;
            }
            offsets.push(bones.len() as u32);
        }
        if held != column.len() {
            return Err("weights name a point that is gone".to_owned());
        }
        if !points.is_empty() {
            self.put("weight-offsets", offsets);
        }
        self.put("weight-bones", bones);
        self.put("weights", values);
        Ok(())
    }
}

fn drawn(column: &Column, faces: &[RowKey]) -> Assembling<Vec<u32>> {
    let next: FxHashMap<u32, u32> = (0..column.len())
        .filter_map(|row| Some((*column.row(row).first()?, column.keys[row][0])))
        .collect();
    let mut order = Vec::with_capacity(faces.len());
    let mut last = FIRST_DRAWN;
    while let Some(&face) = next.get(&last)
        && order.len() < faces.len()
    {
        order.push(face);
        last = face;
    }
    match order.len() == faces.len() {
        true => Ok(order),
        false => Err("the draw order does not reach every face".to_owned()),
    }
}

struct Expected {
    points: Vec<RowKey>,
    faces: Vec<RowKey>,
    edges: Vec<RowKey>,
    corners: Vec<CornerId>,
}

impl Expected {
    fn of(&self, on: ElementKind) -> &[RowKey] {
        match on {
            ElementKind::Point => &self.points,
            ElementKind::Face => &self.faces,
            ElementKind::Edge => &self.edges,
            ElementKind::Corner => &self.corners,
        }
    }

    fn contains(&self, name: &str, column: &Column) -> Assembling {
        let found = match column.on {
            ElementKind::Corner => {
                let held: rustc_hash::FxHashSet<&CornerId> = self.corners.iter().collect();
                column.keys.iter().find(|key| !held.contains(key))
            }
            on => {
                let held = self.of(on);
                column
                    .keys
                    .iter()
                    .find(|key| held.binary_search(key).is_err())
            }
        };
        match found {
            Some(key) => Err(format!("{name} names {key:?}, which is gone")),
            None => Ok(()),
        }
    }

    fn filled(&self, name: &str, column: &Column, default: u32) -> Assembling<Column> {
        self.contains(name, column)?;
        let mut filled = Column::new(column.on);
        let mut held = 0;
        for &key in self.of(column.on) {
            let is_held = column.keys.get(held) == Some(&key);
            filled.push(
                key,
                match is_held {
                    true => column.row(held).to_vec(),
                    false => vec![default],
                },
            );
            held += usize::from(is_held);
        }
        Ok(filled)
    }

    fn arranged(&self, name: &str, column: &Column) -> Assembling<Column> {
        let expected = self.of(column.on);
        let lacking = || format!("{name} lacks values for new elements");
        if expected.len() != column.len() {
            return Err(lacking());
        }
        let mut arranged = Column::new(column.on);
        for key in expected {
            let row = column.keys.binary_search(key).map_err(|_| lacking())?;
            arranged.push(*key, column.row(row).iter().copied());
        }
        Ok(arranged)
    }
}

pub(super) fn renumbered(
    mesh: &Mesh,
    points: &[u32],
    faces: &[u32],
    lineage: Lineage,
    next: [u32; 2],
) -> Result<Mesh, String> {
    let of = |ids: &[u32], new: &[u32]| -> FxHashMap<u32, u32> {
        ids.iter().copied().zip(new.iter().copied()).collect()
    };
    let (points, faces) = (of(&mesh.points, points), of(&mesh.faces, faces));
    let joints = all_joints([joints_of(mesh)]);
    let columns: Columns = tabulate(mesh, &joints)
        .into_iter()
        .map(|(name, column)| {
            let key = |[first, second, third]: RowKey| match column.on {
                ElementKind::Point => point(points[&first]),
                ElementKind::Face => point(faces[&first]),
                ElementKind::Corner => [faces[&first], points[&second], third],
                ElementKind::Edge => {
                    let (one, other) = (points[&first], points[&second]);
                    [one.min(other), one.max(other), third]
                }
            };
            let mut rows: Vec<(RowKey, Vec<u32>)> = (0..column.len())
                .map(|row| {
                    let mut values = column.row(row).to_vec();
                    let renamed = match name.as_str() {
                        "faces" => Some(&points),
                        "draw-order" => Some(&faces),
                        _ => None,
                    };
                    if let Some(renamed) = renamed {
                        for value in &mut values {
                            *value = renamed.get(value).copied().unwrap_or(FIRST_DRAWN);
                        }
                    }
                    (key(column.keys[row]), values)
                })
                .collect();
            rows.sort_unstable_by_key(|(key, _)| *key);
            let mut result = Column::new(column.on);
            for (key, row) in rows {
                result.push(key, row);
            }
            (name, result)
        })
        .collect();
    let header = mesh.header().without_counts().with_lineage(lineage);
    assembled(columns, &joints, header, next)
}

fn assembled(
    columns: Columns,
    joints: &[ElementRef],
    header: MeshHeader,
    [next_point_id, next_face_id]: [u32; 2],
) -> Result<Mesh, String> {
    let arrays = Assembly {
        columns,
        joints,
        header: &header,
        arrays: FxHashMap::default(),
    }
    .finish()?;
    let count = |name: &str| arrays.get(name).map_or(0, |(_, count)| *count);
    header
        .with_counts(next_point_id, next_face_id, &count)
        .read(&mut Assembled { arrays: &arrays })
        .map_err(|array| format!("{array} does not fit the other arrays"))
}

pub(super) fn is_removed(mesh: &Mesh, change: &MeshChange) -> bool {
    let joints = all_joints([joints_of(mesh), &change.joints]);
    joints == change.joints
        && tabulate(mesh, &joints).iter().all(|(name, column)| {
            change
                .columns
                .iter()
                .find(|change| change.column == *name)
                .and_then(|change| column.apply(&change.rows).ok())
                .is_some_and(|left| left.len() == 0)
        })
}
