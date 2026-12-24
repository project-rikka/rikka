use std::collections::{BTreeMap, BTreeSet};

use glam::{Vec2, Vec3};
use rikka_polymesh::Polymesh;
use rikka_rk3d::{
    Digest, Document, ElementRef, Hasher, Key, Mesh, Paint, PaintNode, PartRef, Scope,
    SurfaceMeasure,
};

use crate::error::{Error, Result};
use crate::form;

pub(crate) const MOST_REGIONS: usize = 32;

/// Every face that shows one material, wherever it is worn.
#[derive(Clone, Debug, Default)]
pub struct Canvas {
    pub(crate) parts: Vec<PartRef>,
    pub(crate) triangles: Vec<Facet>,
    pub(crate) regions: Vec<Key>,
}

/// A triangle by the ids of its face and points, in the part with this number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct FacetName {
    pub(crate) part: u32,
    pub(crate) face: u32,
    pub(crate) points: [u32; 3],
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Facet {
    pub(crate) name: FacetName,
    pub(crate) uvs: [Vec2; 3],
    pub(crate) positions: [Vec3; 3],
    pub(crate) normals: [Vec3; 3],
    pub(crate) openness: [f32; 3],
    pub(crate) curvature: [f32; 3],
    pub(crate) regions: u32,
}

fn wanted_regions(paint: &Paint) -> Vec<Key> {
    let regions: BTreeSet<&Key> = paint
        .nodes
        .values()
        .filter_map(|node| match node {
            PaintNode::Region { regions } => Some(regions),
            _ => None,
        })
        .flatten()
        .collect();
    regions.into_iter().cloned().collect()
}

fn reads(paint: &Paint, wanted: impl Fn(&SurfaceMeasure) -> bool) -> bool {
    paint
        .nodes
        .values()
        .any(|node| matches!(node, PaintNode::Surface { by, .. } if wanted(by)))
}

impl Canvas {
    /// Gathers the surface a painting of `material` covers.
    pub fn new(document: &Document, material: &ElementRef, paint: &Paint) -> Result<Canvas> {
        let mut canvas = Canvas {
            parts: Vec::new(),
            triangles: Vec::new(),
            regions: wanted_regions(paint),
        };
        if canvas.regions.len() > MOST_REGIONS {
            return Err(Error::TooMany {
                what: "regions",
                most: MOST_REGIONS,
                given: canvas.regions.len(),
            });
        }
        let mut found: BTreeSet<Key> = BTreeSet::new();
        for (place, part) in document.parts_showing(material) {
            let mesh = &part.mesh;
            let shows = part.faces_showing(&place, material);
            if !shows.contains(&true) {
                continue;
            }
            let uvs = mesh
                .uv_map_or_first(paint.uv.as_ref())
                .ok_or_else(|| Error::NoUv {
                    part: place.to_string(),
                    uv: paint.uv.clone(),
                })?;
            let masks = canvas.masks(mesh, &mut found);
            canvas.parts.push(place);
            canvas.add(mesh, &uvs.values, &masks, paint, &shows);
        }
        if canvas.triangles.is_empty() {
            return Err(Error::Unused);
        }
        match canvas
            .regions
            .iter()
            .find(|region| !found.contains(*region))
        {
            Some(region) => Err(Error::NoRegion(region.clone())),
            None => Ok(canvas),
        }
    }

    /// The surface alone, without measuring its form for any node.
    pub fn plain(document: &Document, material: &ElementRef, uv: Option<Key>) -> Result<Canvas> {
        let paint = Paint {
            size: 1,
            uv,
            nodes: BTreeMap::new(),
            outputs: BTreeMap::new(),
            baked: None,
        };
        Canvas::new(document, material, &paint)
    }

    fn masks(&self, mesh: &Mesh, found: &mut BTreeSet<Key>) -> Vec<u32> {
        let mut masks = vec![0u32; mesh.face_count()];
        for (bit, key) in self.regions.iter().enumerate() {
            let Some(region) = mesh.regions.get(key) else {
                continue;
            };
            found.insert(key.clone());
            for face in region.faces.iter().filter_map(|&id| mesh.face_index(id)) {
                masks[face] |= 1 << bit;
            }
        }
        masks
    }

    fn add(&mut self, mesh: &Mesh, uvs: &[Vec2], masks: &[u32], paint: &Paint, shows: &[bool]) {
        let polymesh: Polymesh = mesh.to_polymesh();
        let normals = polymesh.point_normals();
        let count = mesh.point_count();
        let openness = match reads(paint, |by| *by == SurfaceMeasure::Openness) {
            true => form::openness(&polymesh, &normals),
            false => vec![1.0; count],
        };
        let curvature = match reads(paint, |by| *by == SurfaceMeasure::Curvature) {
            true => form::curvature(&polymesh, &normals),
            false => vec![0.5; count],
        };
        let triangles = mesh.triangles();
        let part = self.parts.len() as u32 - 1;
        for (corners, &face) in triangles.corners.iter().zip(&triangles.faces) {
            let face = face as usize;
            if !shows[face] {
                continue;
            }
            let points = corners.map(|corner| mesh.corners[corner as usize] as usize);
            self.triangles.push(Facet {
                name: FacetName {
                    part,
                    face: mesh.faces[face],
                    points: points.map(|point| mesh.points[point]),
                },
                uvs: corners.map(|corner| uvs[corner as usize]),
                positions: points.map(|point| mesh.positions[point]),
                normals: points.map(|point| normals[point]),
                openness: points.map(|point| openness[point]),
                curvature: points.map(|point| curvature[point]),
                regions: masks[face],
            });
        }
    }
}

/// What the images of a painting depend on: its nodes, the images they read, and the shape of
/// every part that shows the material. `home` is where the material lives.
pub fn digest(
    document: &Document,
    material: &ElementRef,
    home: &Scope,
    paint: &Paint,
) -> Result<Digest> {
    let recipe = Paint {
        baked: None,
        ..paint.clone()
    };
    let regions = wanted_regions(paint);
    let mut hasher = Hasher::new().field(&serde_json::to_vec(&recipe)?);
    for (place, part) in document.parts_showing(material) {
        let mesh = &part.mesh;
        let slots: Vec<u8> = part
            .slots_showing(&place, material)
            .into_iter()
            .map(u8::from)
            .collect();
        hasher = hasher.field(&slots);
        let shape = [
            mesh.positions.digest(),
            mesh.corners.digest(),
            mesh.face_offsets.digest(),
            mesh.face_materials.digest(),
        ];
        let uvs = mesh
            .uv_map_or_first(paint.uv.as_ref())
            .map(|map| map.values.digest());
        let ids = (!regions.is_empty()).then(|| mesh.faces.digest());
        for digest in shape.into_iter().chain(uvs).chain(ids) {
            hasher = hasher.field(&digest.0);
        }
        for region in &regions {
            let faces = mesh.regions.get(region).map(|region| region.faces.digest());
            hasher = match faces {
                Some(digest) => hasher.field(&digest.0),
                None => hasher.field(&[]),
            };
        }
    }
    for image in paint.nodes.values().filter_map(PaintNode::image) {
        if let Some(image) = document.image(&image.resolved(home)) {
            hasher = hasher.field(&image.bytes);
        }
    }
    Ok(hasher.finish())
}
