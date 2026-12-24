use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::{
    Attribute, AttributeValues, ColorDeltas, ColorLayer, CornerDeltas, ElementKind, InBetween,
    Mesh, Morph, MorphCategory, MorphShape, Origin, Region, Spherical, UvMap, Weights,
};
use crate::array::{Array, Element};
use crate::digest::{Digest, Hasher, Lineage};
use crate::document::Names;
use crate::key::Key;
use crate::reference::ElementRef;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MeshHeader {
    lineage: Lineage,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    derived_from: Option<Origin>,
    next_point_id: u32,
    next_face_id: u32,
    points: u32,
    faces: u32,
    corners: u32,
    flat_faces: u32,
    edges: u32,
    spherical: u32,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    arrays: BTreeSet<OptionalArray>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    uv_maps: Vec<UvMapHeader>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    colors: Vec<ColorHeader>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    weights: Option<WeightsHeader>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    attributes: BTreeMap<Key, AttributeHeader>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    regions: BTreeMap<Key, RegionHeader>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    morphs: Vec<MorphHeader>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum OptionalArray {
    DrawOrder,
    FaceMaterials,
    Normals,
    OutlineScale,
    Skinning,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct UvMapHeader {
    key: Key,
    name: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    has_pins: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ColorHeader {
    key: Key,
    name: String,
    on: ElementKind,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WeightsHeader {
    joints: Vec<ElementRef>,
    influences: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum ValueType {
    Bool,
    Integer,
    Float,
    Float2,
    Float3,
    Color,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct AttributeHeader {
    name: String,
    on: ElementKind,
    #[serde(rename = "type")]
    values: ValueType,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RegionHeader {
    name: String,
    faces: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct MorphHeader {
    key: Key,
    name: String,
    #[serde(default, skip_serializing_if = "Names::is_empty")]
    names: Names,
    category: MorphCategory,
    default: f32,
    min: f32,
    max: f32,
    shape: ShapeHeader,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    between: BTreeMap<Key, BetweenHeader>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct BetweenHeader {
    weight: f32,
    shape: ShapeHeader,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ShapeHeader {
    points: u32,
    normals: u32,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    uvs: BTreeMap<Key, u32>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    colors: BTreeMap<Key, u32>,
}

pub(crate) trait StoredArray: Sync {
    fn bytes(&self) -> &[u8];
    fn digest(&self) -> Digest;
}

impl<T: Element> StoredArray for Array<T> {
    fn bytes(&self) -> &[u8] {
        self.as_bytes()
    }

    fn digest(&self) -> Digest {
        self.digest()
    }
}

pub(crate) trait ArrayReader {
    type Error;

    fn read<T: Element>(&mut self, name: &str, count: u32) -> Result<Array<T>, Self::Error>;

    fn mismatch(&self) -> Self::Error;
}

struct Listing<'a> {
    arrays: Vec<(String, &'a dyn StoredArray)>,
}

impl<'a> Listing<'a> {
    fn add<T: Element>(&mut self, name: impl Into<String>, array: &'a Array<T>) {
        if !array.is_empty() {
            self.arrays.push((name.into(), array));
        }
    }

    fn corner_deltas<T: Element>(&mut self, folder: &str, deltas: &'a CornerDeltas<T>) {
        self.add(format!("{folder}/corners"), &deltas.corners);
        self.add(format!("{folder}/values"), &deltas.values);
    }

    fn shape(&mut self, folder: &str, shape: &'a MorphShape) {
        self.add(format!("{folder}/points"), &shape.points);
        self.add(format!("{folder}/positions"), &shape.positions);
        self.corner_deltas(&format!("{folder}/normals"), &shape.normals);
        for (key, deltas) in &shape.uvs {
            self.corner_deltas(&format!("{folder}/uv/{key}"), deltas);
        }
        for (key, deltas) in &shape.colors {
            let folder = format!("{folder}/colors/{key}");
            match deltas {
                ColorDeltas::Points { points, values } => {
                    self.add(format!("{folder}/points"), points);
                    self.add(format!("{folder}/values"), values);
                }
                ColorDeltas::Corners(deltas) => self.corner_deltas(&folder, deltas),
            }
        }
    }
}

fn count(length: usize) -> u32 {
    u32::try_from(length).unwrap_or(u32::MAX)
}

impl Mesh {
    /// The hash of everything the mesh says. Equal meshes have equal ones.
    pub fn digest(&self) -> crate::error::Result<Digest> {
        let header =
            crate::json::encode(&self.header()).map_err(|source| crate::error::Error::Json {
                entry: "mesh".to_owned(),
                source: source.into(),
            })?;
        let arrays = self.arrays();
        let hasher = arrays
            .iter()
            .fold(Hasher::new().field(&header), |hasher, (name, array)| {
                hasher.field(name.as_bytes()).field(&array.digest().0)
            });
        Ok(hasher.finish())
    }

    pub(crate) fn arrays(&self) -> Vec<(String, &dyn StoredArray)> {
        let mut listing = Listing { arrays: Vec::new() };
        listing.add("points", &self.points);
        listing.add("positions", &self.positions);
        listing.add("faces", &self.faces);
        if !self.faces.is_empty() {
            listing.add("face-offsets", &self.face_offsets);
        }
        listing.add("corners", &self.corners);
        listing.add("draw-order", &self.draw_order);
        listing.add("face-materials", &self.face_materials);
        listing.add("flat-faces", &self.flat_faces);
        listing.add("edges", &self.edges);
        listing.add("edge-flags", &self.edge_flags);
        listing.add("normals", &self.normals);
        for map in &self.uv_maps {
            listing.add(format!("uv/{}", map.key), &map.values);
            listing.add(format!("uv-pins/{}", map.key), &map.pins);
        }
        for layer in &self.colors {
            listing.add(format!("colors/{}", layer.key), &layer.values);
        }
        if let Some(weights) = &self.weights {
            if !self.points.is_empty() {
                listing.add("weight-offsets", &weights.offsets);
            }
            listing.add("weight-bones", &weights.bones);
            listing.add("weights", &weights.values);
        }
        listing.add("skinning", &self.skinning);
        listing.add("spherical/points", &self.spherical.points);
        listing.add("spherical/centers", &self.spherical.centers);
        listing.add("spherical/first-radii", &self.spherical.first_radii);
        listing.add("spherical/second-radii", &self.spherical.second_radii);
        listing.add("outline-scale", &self.outline_scale);
        for (key, attribute) in &self.attributes {
            let name = format!("attributes/{key}");
            match &attribute.values {
                AttributeValues::Bool(values) => listing.add(name, values),
                AttributeValues::Integer(values) => listing.add(name, values),
                AttributeValues::Float(values) => listing.add(name, values),
                AttributeValues::Float2(values) => listing.add(name, values),
                AttributeValues::Float3(values) => listing.add(name, values),
                AttributeValues::Color(values) => listing.add(name, values),
            }
        }
        for (key, region) in &self.regions {
            listing.add(format!("regions/{key}"), &region.faces);
        }
        for morph in &self.morphs {
            let folder = format!("morphs/{}", morph.key);
            listing.shape(&folder, &morph.shape);
            for (key, between) in &morph.between {
                listing.shape(&format!("{folder}/between/{key}"), &between.shape);
            }
        }
        listing.arrays
    }

    pub(crate) fn header(&self) -> MeshHeader {
        MeshHeader {
            lineage: self.lineage,
            derived_from: self.derived_from,
            next_point_id: self.next_point_id,
            next_face_id: self.next_face_id,
            points: count(self.points.len()),
            faces: count(self.faces.len()),
            corners: count(self.corners.len()),
            flat_faces: count(self.flat_faces.len()),
            edges: count(self.edges.len()),
            spherical: count(self.spherical.points.len()),
            arrays: [
                (OptionalArray::DrawOrder, self.draw_order.is_empty()),
                (OptionalArray::FaceMaterials, self.face_materials.is_empty()),
                (OptionalArray::Normals, self.normals.is_empty()),
                (OptionalArray::OutlineScale, self.outline_scale.is_empty()),
                (OptionalArray::Skinning, self.skinning.is_empty()),
            ]
            .into_iter()
            .filter(|(_, is_empty)| !is_empty)
            .map(|(array, _)| array)
            .collect(),
            uv_maps: self
                .uv_maps
                .iter()
                .map(|map| UvMapHeader {
                    key: map.key.clone(),
                    name: map.name.clone(),
                    has_pins: !map.pins.is_empty(),
                })
                .collect(),
            colors: self
                .colors
                .iter()
                .map(|layer| ColorHeader {
                    key: layer.key.clone(),
                    name: layer.name.clone(),
                    on: layer.on,
                })
                .collect(),
            weights: self.weights.as_ref().map(|weights| WeightsHeader {
                joints: weights.joints.clone(),
                influences: count(weights.values.len()),
            }),
            attributes: self
                .attributes
                .iter()
                .map(|(key, attribute)| {
                    let header = AttributeHeader {
                        name: attribute.name.clone(),
                        on: attribute.on,
                        values: match attribute.values {
                            AttributeValues::Bool(_) => ValueType::Bool,
                            AttributeValues::Integer(_) => ValueType::Integer,
                            AttributeValues::Float(_) => ValueType::Float,
                            AttributeValues::Float2(_) => ValueType::Float2,
                            AttributeValues::Float3(_) => ValueType::Float3,
                            AttributeValues::Color(_) => ValueType::Color,
                        },
                    };
                    (key.clone(), header)
                })
                .collect(),
            regions: self
                .regions
                .iter()
                .map(|(key, region)| {
                    let header = RegionHeader {
                        name: region.name.clone(),
                        faces: count(region.faces.len()),
                    };
                    (key.clone(), header)
                })
                .collect(),
            morphs: self.morphs.iter().map(MorphHeader::from_morph).collect(),
        }
    }
}

impl MorphHeader {
    fn from_morph(morph: &Morph) -> MorphHeader {
        MorphHeader {
            key: morph.key.clone(),
            name: morph.name.clone(),
            names: morph.names.clone(),
            category: morph.category,
            default: morph.default,
            min: morph.min,
            max: morph.max,
            shape: ShapeHeader::from_shape(&morph.shape),
            between: morph
                .between
                .iter()
                .map(|(key, between)| {
                    let header = BetweenHeader {
                        weight: between.weight,
                        shape: ShapeHeader::from_shape(&between.shape),
                    };
                    (key.clone(), header)
                })
                .collect(),
        }
    }
}

impl ShapeHeader {
    fn from_shape(shape: &MorphShape) -> ShapeHeader {
        ShapeHeader {
            points: count(shape.points.len()),
            normals: count(shape.normals.values.len()),
            uvs: shape
                .uvs
                .iter()
                .map(|(key, deltas)| (key.clone(), count(deltas.values.len())))
                .collect(),
            colors: shape
                .colors
                .iter()
                .map(|(key, deltas)| {
                    let values = match deltas {
                        ColorDeltas::Points { values, .. } => values,
                        ColorDeltas::Corners(deltas) => &deltas.values,
                    };
                    (key.clone(), count(values.len()))
                })
                .collect(),
        }
    }

    fn read<R: ArrayReader>(
        self,
        folder: &str,
        colors: &[ColorHeader],
        reader: &mut R,
    ) -> Result<MorphShape, R::Error> {
        Ok(MorphShape {
            points: reader.read(&format!("{folder}/points"), self.points)?,
            positions: reader.read(&format!("{folder}/positions"), self.points)?,
            normals: corner_deltas(&format!("{folder}/normals"), self.normals, reader)?,
            uvs: self
                .uvs
                .into_iter()
                .map(|(key, count)| {
                    let deltas = corner_deltas(&format!("{folder}/uv/{key}"), count, reader)?;
                    Ok((key, deltas))
                })
                .collect::<Result<_, _>>()?,
            colors: self
                .colors
                .into_iter()
                .map(|(key, count)| {
                    let folder = format!("{folder}/colors/{key}");
                    let on = colors.iter().find(|layer| layer.key == key);
                    let deltas = match on.map(|layer| layer.on) {
                        Some(ElementKind::Point) => ColorDeltas::Points {
                            points: reader.read(&format!("{folder}/points"), count)?,
                            values: reader.read(&format!("{folder}/values"), count)?,
                        },
                        _ => ColorDeltas::Corners(corner_deltas(&folder, count, reader)?),
                    };
                    Ok((key, deltas))
                })
                .collect::<Result<_, _>>()?,
        })
    }
}

fn corner_deltas<T: Element, R: ArrayReader>(
    folder: &str,
    count: u32,
    reader: &mut R,
) -> Result<CornerDeltas<T>, R::Error> {
    Ok(CornerDeltas {
        corners: reader.read(&format!("{folder}/corners"), count)?,
        values: reader.read(&format!("{folder}/values"), count)?,
    })
}

impl MeshHeader {
    fn optional<T: Element, R: ArrayReader>(
        &self,
        array: OptionalArray,
        name: &str,
        count: u32,
        reader: &mut R,
    ) -> Result<Array<T>, R::Error> {
        match self.arrays.contains(&array) {
            true => reader.read(name, count),
            false => Ok(Array::new()),
        }
    }

    pub(crate) fn lineage(&self) -> Lineage {
        self.lineage
    }

    pub(crate) fn read<R: ArrayReader>(self, reader: &mut R) -> Result<Mesh, R::Error> {
        let elements = |on: ElementKind| match on {
            ElementKind::Point => self.points,
            ElementKind::Edge => self.edges,
            ElementKind::Face => self.faces,
            ElementKind::Corner => self.corners,
        };
        let offsets = |name: &str, count: u32, reader: &mut R| match count {
            0 => Ok(Array::from(vec![0])),
            count => reader.read(name, count.saturating_add(1)),
        };
        let mesh = Mesh {
            lineage: self.lineage,
            derived_from: self.derived_from,
            next_point_id: self.next_point_id,
            next_face_id: self.next_face_id,
            points: reader.read("points", self.points)?,
            positions: reader.read("positions", self.points)?,
            faces: reader.read("faces", self.faces)?,
            face_offsets: offsets("face-offsets", self.faces, reader)?,
            corners: reader.read("corners", self.corners)?,
            draw_order: self.optional(
                OptionalArray::DrawOrder,
                "draw-order",
                self.faces,
                reader,
            )?,
            face_materials: self.optional(
                OptionalArray::FaceMaterials,
                "face-materials",
                self.faces,
                reader,
            )?,
            flat_faces: reader.read("flat-faces", self.flat_faces)?,
            edges: reader.read("edges", self.edges)?,
            edge_flags: reader.read("edge-flags", self.edges)?,
            normals: self.optional(OptionalArray::Normals, "normals", self.corners, reader)?,
            uv_maps: self
                .uv_maps
                .iter()
                .map(|map| {
                    Ok(UvMap {
                        key: map.key.clone(),
                        name: map.name.clone(),
                        values: reader.read(&format!("uv/{}", map.key), self.corners)?,
                        pins: match map.has_pins {
                            true => reader.read(&format!("uv-pins/{}", map.key), self.corners)?,
                            false => Array::new(),
                        },
                    })
                })
                .collect::<Result<_, _>>()?,
            colors: self
                .colors
                .iter()
                .map(|layer| {
                    Ok(ColorLayer {
                        key: layer.key.clone(),
                        name: layer.name.clone(),
                        on: layer.on,
                        values: reader
                            .read(&format!("colors/{}", layer.key), elements(layer.on))?,
                    })
                })
                .collect::<Result<_, _>>()?,
            weights: match &self.weights {
                Some(weights) => Some(Weights {
                    joints: weights.joints.clone(),
                    offsets: offsets("weight-offsets", self.points, reader)?,
                    bones: reader.read("weight-bones", weights.influences)?,
                    values: reader.read("weights", weights.influences)?,
                }),
                None => None,
            },
            skinning: self.optional(OptionalArray::Skinning, "skinning", self.points, reader)?,
            spherical: Spherical {
                points: reader.read("spherical/points", self.spherical)?,
                centers: reader.read("spherical/centers", self.spherical)?,
                first_radii: reader.read("spherical/first-radii", self.spherical)?,
                second_radii: reader.read("spherical/second-radii", self.spherical)?,
            },
            outline_scale: self.optional(
                OptionalArray::OutlineScale,
                "outline-scale",
                self.points,
                reader,
            )?,
            attributes: self
                .attributes
                .iter()
                .map(|(key, attribute)| {
                    let name = format!("attributes/{key}");
                    let count = elements(attribute.on);
                    let values = match attribute.values {
                        ValueType::Bool => AttributeValues::Bool(reader.read(&name, count)?),
                        ValueType::Integer => AttributeValues::Integer(reader.read(&name, count)?),
                        ValueType::Float => AttributeValues::Float(reader.read(&name, count)?),
                        ValueType::Float2 => AttributeValues::Float2(reader.read(&name, count)?),
                        ValueType::Float3 => AttributeValues::Float3(reader.read(&name, count)?),
                        ValueType::Color => AttributeValues::Color(reader.read(&name, count)?),
                    };
                    let attribute = Attribute {
                        name: attribute.name.clone(),
                        on: attribute.on,
                        values,
                    };
                    Ok((key.clone(), attribute))
                })
                .collect::<Result<_, _>>()?,
            regions: self
                .regions
                .iter()
                .map(|(key, region)| {
                    let region = Region {
                        name: region.name.clone(),
                        faces: reader.read(&format!("regions/{key}"), region.faces)?,
                    };
                    Ok((key.clone(), region))
                })
                .collect::<Result<_, _>>()?,
            morphs: self
                .morphs
                .iter()
                .map(|morph| {
                    let folder = format!("morphs/{}", morph.key);
                    Ok(Morph {
                        key: morph.key.clone(),
                        name: morph.name.clone(),
                        names: morph.names.clone(),
                        category: morph.category,
                        default: morph.default,
                        min: morph.min,
                        max: morph.max,
                        shape: morph.shape.clone().read(&folder, &self.colors, reader)?,
                        between: morph
                            .between
                            .iter()
                            .map(|(key, between)| {
                                let folder = format!("{folder}/between/{key}");
                                let between = InBetween {
                                    weight: between.weight,
                                    shape: between.shape.clone().read(
                                        &folder,
                                        &self.colors,
                                        reader,
                                    )?,
                                };
                                Ok((key.clone(), between))
                            })
                            .collect::<Result<_, _>>()?,
                    })
                })
                .collect::<Result<_, _>>()?,
        };
        match mesh.header() == self {
            true => Ok(mesh),
            false => Err(reader.mismatch()),
        }
    }
}

impl MeshHeader {
    pub(crate) fn without_counts(mut self) -> MeshHeader {
        self.next_point_id = 0;
        self.next_face_id = 0;
        for count in [
            &mut self.points,
            &mut self.faces,
            &mut self.corners,
            &mut self.flat_faces,
            &mut self.edges,
            &mut self.spherical,
        ] {
            *count = 0;
        }
        self.arrays.clear();
        self.uv_maps.iter_mut().for_each(|map| map.has_pins = false);
        if let Some(weights) = &mut self.weights {
            weights.influences = 0;
        }
        for region in self.regions.values_mut() {
            region.faces = 0;
        }
        for morph in &mut self.morphs {
            morph.shape.clear();
            for between in morph.between.values_mut() {
                between.shape.clear();
            }
        }
        self
    }

    pub(crate) fn with_lineage(self, lineage: Lineage) -> MeshHeader {
        MeshHeader {
            lineage,
            derived_from: None,
            ..self
        }
    }

    pub(crate) fn is_bool(&self, array: &str) -> bool {
        array
            .strip_prefix("attributes/")
            .and_then(|key| self.attributes.get(key))
            .is_some_and(|attribute| attribute.values == ValueType::Bool)
    }

    pub(crate) fn with_counts(
        mut self,
        next_point_id: u32,
        next_face_id: u32,
        count: &dyn Fn(&str) -> u32,
    ) -> MeshHeader {
        self.next_point_id = next_point_id;
        self.next_face_id = next_face_id;
        self.points = count("points");
        self.faces = count("faces");
        self.corners = count("corners");
        self.flat_faces = count("flat-faces");
        self.edges = count("edges");
        self.spherical = count("spherical/points");
        self.arrays = [
            (OptionalArray::DrawOrder, "draw-order"),
            (OptionalArray::FaceMaterials, "face-materials"),
            (OptionalArray::Normals, "normals"),
            (OptionalArray::OutlineScale, "outline-scale"),
            (OptionalArray::Skinning, "skinning"),
        ]
        .into_iter()
        .filter(|(_, name)| count(name) > 0)
        .map(|(array, _)| array)
        .collect();
        for map in &mut self.uv_maps {
            map.has_pins = count(&format!("uv-pins/{}", map.key)) > 0;
        }
        if let Some(weights) = &mut self.weights {
            weights.influences = count("weights");
        }
        for (key, region) in &mut self.regions {
            region.faces = count(&format!("regions/{key}"));
        }
        for morph in &mut self.morphs {
            let folder = format!("morphs/{}", morph.key);
            morph.shape.fill(&folder, count);
            for (key, between) in &mut morph.between {
                between
                    .shape
                    .fill(&format!("{folder}/between/{key}"), count);
            }
        }
        self
    }

    pub(crate) fn joints(&self) -> &[ElementRef] {
        self.weights
            .as_ref()
            .map_or(&[], |weights| weights.joints.as_slice())
    }

    pub(crate) fn has_weights(&self) -> bool {
        self.weights.is_some()
    }
}

impl ShapeHeader {
    fn clear(&mut self) {
        self.points = 0;
        self.normals = 0;
        self.uvs.values_mut().for_each(|count| *count = 0);
        self.colors.values_mut().for_each(|count| *count = 0);
    }

    fn fill(&mut self, folder: &str, count: &dyn Fn(&str) -> u32) {
        self.points = count(&format!("{folder}/points"));
        self.normals = count(&format!("{folder}/normals/values"));
        for (key, values) in &mut self.uvs {
            *values = count(&format!("{folder}/uv/{key}/values"));
        }
        for (key, values) in &mut self.colors {
            *values = count(&format!("{folder}/colors/{key}/values"));
        }
    }
}
