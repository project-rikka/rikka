use std::collections::hash_map::Entry;

use glam::{Vec2, Vec3, Vec4};
use rustc_hash::FxHashMap;

use crate::detail::{MeshDetail, UvSet};
use crate::mesh::{Mesh, Submesh, Vertices};
use crate::polygon::Triangulator;
use crate::polygons::Polygons;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Corner {
    pub position: Vec3,
    pub normal: Vec3,
    pub tangent: Option<Vec4>,
    pub uv: Option<Vec2>,
    pub color: Option<[u8; 4]>,
}

impl Corner {
    #[must_use]
    pub fn new(position: Vec3, normal: Vec3) -> Self {
        Self {
            position,
            normal,
            tangent: None,
            uv: None,
            color: None,
        }
    }

    #[must_use]
    pub fn color_from(color: Vec4) -> [u8; 4] {
        color
            .to_array()
            .map(|channel| (channel.clamp(0.0, 1.0) * 255.0).round() as u8)
    }
}

#[derive(PartialEq, Eq, Hash)]
struct Key {
    control: u32,
    position: [u32; 3],
    normal: [u32; 3],
    tangent: [u32; 4],
    uv: [u32; 2],
    color: Option<[u8; 4]>,
    extra: u32,
}

fn bits<const N: usize>(values: [f32; N]) -> [u32; N] {
    values.map(|value| match value.is_nan() {
        true => 0,
        false => (value + 0.0).to_bits(),
    })
}

#[derive(Debug)]
pub struct Assembled {
    pub mesh: Mesh,
    pub slots: Vec<u32>,
    pub controls: Vec<u32>,
}

impl Assembled {
    #[must_use]
    pub fn control_vertices(&self, controls: usize) -> ControlVertices {
        let mut offsets = vec![0u32; controls + 1];
        for &control in &self.controls {
            if let Some(count) = offsets.get_mut(control as usize + 1) {
                *count += 1;
            }
        }
        for control in 0..controls {
            offsets[control + 1] += offsets[control];
        }
        let mut cursor = offsets.clone();
        let mut vertices = vec![0u32; offsets[controls] as usize];
        for (vertex, &control) in self.controls.iter().enumerate() {
            if (control as usize) < controls {
                let slot = &mut cursor[control as usize];
                vertices[*slot as usize] = vertex as u32;
                *slot += 1;
            }
        }
        ControlVertices { offsets, vertices }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ControlVertices {
    offsets: Vec<u32>,
    vertices: Vec<u32>,
}

impl ControlVertices {
    #[must_use]
    pub fn len(&self) -> usize {
        self.offsets.len().saturating_sub(1)
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[must_use]
    pub fn of(&self, control: usize) -> &[u32] {
        match (self.offsets.get(control), self.offsets.get(control + 1)) {
            (Some(&start), Some(&end)) => &self.vertices[start as usize..end as usize],
            _ => &[],
        }
    }
}

#[derive(Default)]
pub struct MeshAssembler {
    vertices: Vertices,
    welded: FxHashMap<Key, u32>,
    controls: Vec<u32>,
    triangles: Vec<[u32; 3]>,
    slots: Vec<u32>,
    tangents: bool,
    uvs: bool,
    colors: bool,
    uv_sets: Vec<UvSet>,
    extras: FxHashMap<Vec<[u32; 2]>, u32>,
    outline: Vec<Vec3>,
    triangulator: Triangulator,
    polygon_offsets: Vec<u32>,
    polygon_corners: Vec<u32>,
    polygon_slots: Vec<u32>,
    bare_triangles: bool,
}

impl MeshAssembler {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn with_capacity(corners: usize) -> Self {
        let mut assembler = Self::default();
        assembler.welded.reserve(corners);
        assembler
    }

    #[must_use]
    pub fn vertex_count(&self) -> usize {
        self.controls.len()
    }

    pub fn uv_sets(&mut self, names: impl IntoIterator<Item = String>) {
        self.uv_sets = names
            .into_iter()
            .map(|name| UvSet {
                name,
                uvs: Vec::new(),
            })
            .collect();
    }

    pub fn corner(&mut self, control: u32, corner: Corner) -> u32 {
        self.corner_with(control, corner, &[])
    }

    pub fn corner_with(&mut self, control: u32, corner: Corner, uvs: &[Vec2]) -> u32 {
        let extra = match uvs.is_empty() {
            true => 0,
            false => {
                let next = self.extras.len() as u32 + 1;
                let key = uvs.iter().map(|uv| bits(uv.to_array())).collect();
                *self.extras.entry(key).or_insert(next)
            }
        };
        let key = Key {
            control,
            position: bits(corner.position.to_array()),
            normal: bits(corner.normal.to_array()),
            tangent: bits(corner.tangent.unwrap_or(Vec4::ZERO).to_array()),
            uv: bits(corner.uv.unwrap_or(Vec2::ZERO).to_array()),
            color: corner.color,
            extra,
        };
        let slot = match self.welded.entry(key) {
            Entry::Occupied(welded) => return *welded.get(),
            Entry::Vacant(slot) => slot,
        };
        let vertex = self.controls.len() as u32;
        slot.insert(vertex);
        self.vertices.positions.push(corner.position);
        self.vertices.normals.push(corner.normal);
        self.vertices
            .tangents
            .push(corner.tangent.unwrap_or(Vec4::X));
        self.vertices.uvs.push(corner.uv.unwrap_or(Vec2::ZERO));
        self.vertices.colors.push(corner.color.unwrap_or([255; 4]));
        self.tangents |= corner.tangent.is_some();
        self.uvs |= corner.uv.is_some();
        self.colors |= corner.color.is_some();
        for (index, set) in self.uv_sets.iter_mut().enumerate() {
            set.uvs.push(uvs.get(index).copied().unwrap_or(Vec2::ZERO));
        }
        self.controls.push(control);
        vertex
    }

    pub fn triangle(&mut self, vertices: [u32; 3], slot: u32) {
        self.bare_triangles = true;
        self.push_triangle(vertices, slot);
    }

    pub fn polygon(&mut self, vertices: &[u32], slot: u32) {
        if vertices.len() < 3 {
            return;
        }
        self.record_polygon(vertices, slot);
        self.outline.clear();
        self.outline.extend(
            vertices
                .iter()
                .map(|&vertex| self.vertices.positions[vertex as usize]),
        );
        for &[a, b, c] in self.triangulator.triangulate(&self.outline) {
            self.triangles.push([
                vertices[a as usize],
                vertices[b as usize],
                vertices[c as usize],
            ]);
            self.slots.push(slot);
        }
    }

    fn record_polygon(&mut self, vertices: &[u32], slot: u32) {
        if self.polygon_offsets.is_empty() {
            self.polygon_offsets.push(0);
        }
        self.polygon_corners.extend_from_slice(vertices);
        self.polygon_offsets.push(self.polygon_corners.len() as u32);
        self.polygon_slots.push(slot);
    }

    fn push_triangle(&mut self, vertices: [u32; 3], slot: u32) {
        self.triangles.push(vertices);
        self.slots.push(slot);
    }

    #[must_use]
    pub fn finish(mut self, name: &str) -> Assembled {
        let mut order: Vec<u32> = (0..self.triangles.len() as u32).collect();
        order.sort_by_key(|&triangle| self.slots[triangle as usize]);

        let mut indices = Vec::with_capacity(self.triangles.len() * 3);
        let mut submeshes: Vec<Submesh> = Vec::new();
        let mut slots: Vec<u32> = Vec::new();
        for triangle in order {
            let slot = self.slots[triangle as usize];
            match submeshes.last_mut() {
                Some(submesh) if slots.last() == Some(&slot) => submesh.index_count += 3,
                _ => {
                    slots.push(slot);
                    submeshes.push(Submesh {
                        first_index: indices.len() as u32,
                        index_count: 3,
                        ..Submesh::default()
                    });
                }
            }
            indices.extend_from_slice(&self.triangles[triangle as usize]);
        }

        if !self.tangents {
            self.vertices.tangents.clear();
        }
        if !self.uvs {
            self.vertices.uvs.clear();
        }
        if !self.colors {
            self.vertices.colors.clear();
        }
        let polygons = (!self.bare_triangles && !self.polygon_slots.is_empty()).then(|| Polygons {
            vertex_points: self.controls.clone(),
            offsets: self.polygon_offsets,
            corner_vertices: self.polygon_corners,
            submeshes: self
                .polygon_slots
                .iter()
                .map(|slot| {
                    slots
                        .binary_search(slot)
                        .map_or(0, |submesh| submesh as u32)
                })
                .collect(),
        });
        Assembled {
            mesh: Mesh {
                name: name.to_owned(),
                vertices: self.vertices,
                indices,
                submeshes,
                morph_targets: Vec::new(),
                polygons,
                detail: (!self.uv_sets.is_empty()).then(|| MeshDetail {
                    uv_sets: self.uv_sets,
                    ..MeshDetail::default()
                }),
            },
            slots,
            controls: self.controls,
        }
    }
}

impl std::fmt::Debug for MeshAssembler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MeshAssembler")
            .field("vertices", &self.controls.len())
            .field("triangles", &self.triangles.len())
            .finish_non_exhaustive()
    }
}
