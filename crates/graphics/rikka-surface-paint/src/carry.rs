use std::collections::{BTreeMap, BTreeSet};

use glam::Vec3;
use rikka_image::Png;
use rikka_rk3d::{Document, ElementRef, ImageFormat, Key, Owner, Paint, PaintNode, Scope};
use rikka_spatial::TriangleBvh;
use rustc_hash::FxHashMap;

use crate::PARALLEL;
use crate::bake::decoded;
use crate::canvas::{Canvas, Facet, FacetName};
use crate::error::{Error, Result};
use crate::margin::Margin;
use crate::sample::Pixels;
use crate::texels::{Texels, shares};

/// Where the surface was in the map before.
struct Before {
    canvas: Canvas,
    facets: FxHashMap<FacetName, u32>,
    tree: Option<TriangleBvh>,
    /// The numbers its parts have in the other canvas.
    parts: Vec<Option<u32>>,
}

impl Before {
    fn new(canvas: Canvas, now: &Canvas) -> Before {
        let parts: Vec<Option<u32>> = canvas
            .parts
            .iter()
            .map(|part| {
                let place = now.parts.iter().position(|known| known == part)?;
                Some(place as u32)
            })
            .collect();
        let facets = canvas.triangles.iter().enumerate();
        Before {
            facets: facets
                .filter_map(|(index, facet)| {
                    let part = parts[facet.name.part as usize]?;
                    Some((FacetName { part, ..facet.name }, index as u32))
                })
                .collect(),
            tree: TriangleBvh::from_triangles(canvas.triangles.iter().map(|facet| facet.positions))
                .ok(),
            parts,
            canvas,
        }
    }

    fn same(&self, facet: &Facet) -> Option<&Facet> {
        let index = self.facets.get(&facet.name)?;
        Some(&self.canvas.triangles[*index as usize])
    }

    fn has_moved(&self, now: &Canvas) -> bool {
        let is_known = |facet: &Facet| self.same(facet).is_some_and(|was| was.uvs == facet.uvs);
        self.parts.iter().flatten().count() != now.parts.len()
            || !now.triangles.iter().all(is_known)
    }
}

fn mixed<T>(values: [T; 3], [a, b, c]: [f32; 3]) -> T
where
    T: std::ops::Mul<f32, Output = T> + std::ops::Add<Output = T> + Copy,
{
    values[0] * a + values[1] * b + values[2] * c
}

/// The pixels where the surface has them now.
fn carried(before: &Before, now: &Canvas, pixels: Pixels<'_>, size: u32) -> Vec<[u8; 4]> {
    let texels = Texels::new(now, size);
    let indices: Vec<u32> = (0..texels.places.len() as u32).collect();
    let is_as_large = (pixels.width, pixels.height) == (size, size);
    let colors = PARALLEL.map(&indices, |&index| {
        let place = texels.places[index as usize];
        let facet = &now.triangles[texels.owners[index as usize] as usize];
        let shares = shares(facet, place, size);
        if let Some(was) = before.same(facet) {
            return match was.uvs == facet.uvs && is_as_large {
                true => pixels.rgba[place as usize],
                false => pixels.sample(mixed(was.uvs, shares)),
            };
        }
        let at: Vec3 = mixed(facet.positions, shares);
        let near = before
            .tree
            .as_ref()
            .and_then(|tree| tree.closest_point(at, f32::INFINITY));
        near.map_or([0; 4], |near| {
            let was = &before.canvas.triangles[near.triangle as usize];
            pixels.sample(mixed(was.uvs, near.barycentric.to_array()))
        })
    });
    let mut moved = vec![[0; 4]; size as usize * size as usize];
    for (&place, color) in texels.places.iter().zip(colors) {
        moved[place as usize] = color;
    }
    Margin::new(&texels.places, size).fill(&mut moved, [0; 4]);
    moved
}

fn followers(paint: &Paint, home: &Scope) -> BTreeSet<ElementRef> {
    let images = paint.nodes.values().filter_map(|node| match node {
        PaintNode::Image {
            image,
            follows: true,
        } => Some(image.resolved(home)),
        _ => None,
    });
    images.collect()
}

/// Whether every part that shows a material has its faces where they were in the map, told by
/// what the parts hold without looking at any face.
fn lies_alike(before: &Document, now: &Document, material: &ElementRef, uv: Option<&Key>) -> bool {
    let shape = |document: &Document| -> Vec<_> {
        let parts = document.parts_showing(material);
        parts
            .map(|(place, part)| {
                let mesh = &part.mesh;
                let map = mesh.uv_map_or_first(uv).map(|map| map.values.digest());
                let held = [
                    mesh.points.digest(),
                    mesh.faces.digest(),
                    mesh.corners.digest(),
                    mesh.face_materials.digest(),
                ];
                (place, held, map)
            })
            .collect()
    };
    shape(before) == shape(now)
}

/// Moves the pixels of images that stay on the surface to where its UV maps are now. `before` is
/// the document they still fit. Images that were changed besides are left alone. Answers which
/// were moved.
pub fn carry(before: &Document, document: &mut Document) -> Result<Vec<ElementRef>> {
    let mut moved: BTreeMap<ElementRef, Vec<u8>> = BTreeMap::new();
    let owners: Vec<Owner> = document.owners().collect();
    for owner in &owners {
        let home = Scope::Owner(owner.clone());
        let materials = document.materials_of(owner).into_iter();
        for (key, material) in materials.flat_map(|held| &held.materials) {
            let reference = ElementRef::owned(owner.clone(), key.clone());
            let was = before.material(&reference);
            let (Some(paint), Some(was)) = (
                material.paint.as_deref(),
                was.and_then(|was| was.paint.as_deref()),
            ) else {
                continue;
            };
            let images: Vec<ElementRef> = followers(paint, &home)
                .into_iter()
                .filter(|image| {
                    let now = document.image(image).map(|image| &image.bytes);
                    now.is_some() && now == before.image(image).map(|image| &image.bytes)
                })
                .collect();
            let is_there =
                was.uv == paint.uv && lies_alike(before, document, &reference, paint.uv.as_ref());
            if images.is_empty() || is_there {
                continue;
            }
            let canvases = (
                Canvas::plain(before, &reference, was.uv.clone()),
                Canvas::plain(document, &reference, paint.uv.clone()),
            );
            let (Ok(old), Ok(now)) = canvases else {
                continue;
            };
            let old = Before::new(old, &now);
            if !old.has_moved(&now) {
                continue;
            }
            for image in images {
                let held = decoded(before, &home, &image)?;
                if held.is_plain() {
                    continue;
                }
                let size = paint.size.max(held.width).max(held.height);
                let pixels = carried(&old, &now, held.pixels(), size);
                let png = rikka_image::Image::from_rgba8(size, size, pixels.into_flattened())
                    .and_then(|image| image.encode(Png))
                    .map_err(|error| Error::BadImage {
                        image: image.clone(),
                        reason: error.to_string(),
                    })?;
                moved.insert(image, png);
            }
        }
    }
    let done = moved.keys().cloned().collect();
    for (image, png) in moved {
        if let Some(held) = document.image_mut(&image) {
            held.bytes = png.into();
            held.format = ImageFormat::Png;
        }
    }
    Ok(done)
}
