use rikka_model_core::glam::{Mat4, Vec2, Vec3};
use rikka_model_core::{MaterialId, Mesh, NodeId};

use crate::posing::Posing;
use crate::ray::Ray;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Filter<'a> {
    All,
    Only(MaterialId),
    Except(&'a [MaterialId]),
}

impl Filter<'_> {
    fn keeps(&self, material: Option<MaterialId>) -> bool {
        match self {
            Self::All => true,
            Self::Only(only) => material == Some(*only),
            Self::Except(hidden) => material.is_none_or(|material| !hidden.contains(&material)),
        }
    }

    fn poses(&self, mesh: &Mesh) -> bool {
        match self {
            Self::Only(only) => mesh
                .submeshes
                .iter()
                .any(|submesh| submesh.material == Some(*only)),
            Self::All | Self::Except(_) => true,
        }
    }
}

fn kept_triangles(
    mesh: &Mesh,
    filter: Filter<'_>,
    count: u32,
) -> Vec<([u32; 3], Option<MaterialId>)> {
    let indices = &mesh.indices;
    let whole = [(0..indices.len(), None)];
    let ranges: Vec<(std::ops::Range<usize>, Option<MaterialId>)> = match mesh.submeshes.is_empty()
    {
        true => whole.into(),
        false => mesh
            .submeshes
            .iter()
            .map(|submesh| {
                let from = (submesh.first_index as usize).min(indices.len());
                let to = (from + submesh.index_count as usize).min(indices.len());
                (from..to, submesh.material)
            })
            .collect(),
    };
    ranges
        .into_iter()
        .filter(|(_, material)| filter.keeps(*material))
        .flat_map(|(range, material)| {
            indices[range]
                .as_chunks::<3>()
                .0
                .iter()
                .filter(|corners| corners.iter().all(|corner| *corner < count))
                .map(move |corners| (*corners, material))
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Triangle {
    pub corners: [u32; 3],
    pub material: Option<MaterialId>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub triangle: usize,
    pub material: Option<MaterialId>,
    pub distance: f32,
    pub point: Vec3,
    pub normal: Vec3,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PosedMesh {
    sources: Vec<(NodeId, u32)>,
    points: Vec<Vec3>,
    normals: Vec<Vec3>,
    uvs: Vec<Vec2>,
    triangles: Vec<Triangle>,
}

impl PosedMesh {
    #[must_use]
    pub fn new(posing: &impl Posing, filter: Filter<'_>) -> PosedMesh {
        let model = posing.model();
        let transform = posing.transform();
        let mut posed = PosedMesh::default();
        for (index, node) in model.nodes.iter().enumerate() {
            let Some(mesh) = node.mesh.map(|mesh| model.mesh(mesh)) else {
                continue;
            };
            if !filter.poses(mesh) {
                continue;
            }
            let id = NodeId(index as u32);
            let palette: Vec<Mat4> = node
                .skin
                .filter(|_| mesh.vertices.is_skinned())
                .map(|skin| {
                    posing
                        .joints(skin)
                        .iter()
                        .map(|joint| transform * *joint)
                        .collect()
                })
                .unwrap_or_default();
            let placing = Placing {
                world: transform * posing.world(id),
                palette,
                morphs: posing.morphs(id),
            };
            posed.place(id, mesh, &placing, filter);
        }
        posed
    }

    fn place(&mut self, node: NodeId, mesh: &Mesh, placing: &Placing<'_>, filter: Filter<'_>) {
        let first = self.points.len() as u32;
        let vertices = &mesh.vertices;
        let count = vertices.positions.len();
        let kept = kept_triangles(mesh, filter, count as u32);
        let (picked, remap) = match filter {
            Filter::All => ((0..count as u32).collect::<Vec<u32>>(), None),
            Filter::Only(_) | Filter::Except(_) => {
                let mut remap = vec![u32::MAX; count];
                let mut picked = Vec::new();
                for corner in kept.iter().flat_map(|(corners, _)| corners) {
                    let local = &mut remap[*corner as usize];
                    if *local == u32::MAX {
                        *local = picked.len() as u32;
                        picked.push(*corner);
                    }
                }
                (picked, Some(remap))
            }
        };
        let local = |vertex: u32| match &remap {
            Some(remap) => remap
                .get(vertex as usize)
                .copied()
                .filter(|at| *at != u32::MAX),
            None => (vertex < count as u32).then_some(vertex),
        };
        let mut positions: Vec<Vec3> = picked
            .iter()
            .map(|vertex| vertices.positions[*vertex as usize])
            .collect();
        for (target, weight) in mesh.morph_targets.iter().zip(placing.morphs) {
            if *weight == 0.0 {
                continue;
            }
            for (vertex, delta) in target.vertices.iter().zip(&target.positions) {
                if let Some(at) = local(*vertex) {
                    positions[at as usize] += *delta * *weight;
                }
            }
        }
        let skinned = !placing.palette.is_empty();
        for (&index, position) in picked.iter().zip(&positions) {
            let index = index as usize;
            let matrix = match skinned {
                true => placing.blend(
                    vertices.joints.get(index).copied().unwrap_or_default(),
                    vertices
                        .weights
                        .get(index)
                        .copied()
                        .unwrap_or_default()
                        .to_array(),
                ),
                false => placing.world,
            };
            self.sources.push((node, index as u32));
            self.points.push(matrix.transform_point3(*position));
            let normal = vertices.normals.get(index).copied().unwrap_or(Vec3::ZERO);
            self.normals
                .push(matrix.transform_vector3(normal).normalize_or_zero());
            self.uvs
                .push(vertices.uvs.get(index).copied().unwrap_or(Vec2::ZERO));
        }
        self.triangles
            .extend(kept.into_iter().filter_map(|(corners, material)| {
                let [a, b, c] = corners.map(local);
                Some(Triangle {
                    corners: [a?, b?, c?].map(|corner| corner + first),
                    material,
                })
            }));
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.points.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    #[must_use]
    pub fn sources(&self) -> &[(NodeId, u32)] {
        &self.sources
    }

    #[must_use]
    pub fn points(&self) -> &[Vec3] {
        &self.points
    }

    #[must_use]
    pub fn normals(&self) -> &[Vec3] {
        &self.normals
    }

    #[must_use]
    pub fn uvs(&self) -> &[Vec2] {
        &self.uvs
    }

    #[must_use]
    pub fn triangles(&self) -> &[Triangle] {
        &self.triangles
    }

    #[must_use]
    pub fn corners(&self, triangle: &Triangle) -> [Vec3; 3] {
        triangle.corners.map(|corner| self.points[corner as usize])
    }

    #[must_use]
    pub fn cast(&self, ray: &Ray) -> Option<Hit> {
        let (triangle, crossing) = self
            .triangles
            .iter()
            .enumerate()
            .filter_map(|(at, triangle)| Some((at, ray.crossing(self.corners(triangle))?)))
            .min_by(|(one, a), (two, b)| a.along.total_cmp(&b.along).then(one.cmp(two)))?;
        let [a, b, c] = self.corners(&self.triangles[triangle]);
        let face = (b - a).cross(c - a).normalize_or_zero();
        let normal = match face.dot(ray.direction) > 0.0 {
            true => -face,
            false => face,
        };
        Some(Hit {
            triangle,
            material: self.triangles[triangle].material,
            distance: crossing.along,
            point: ray.at(crossing.along),
            normal,
        })
    }
}

#[must_use]
pub fn nearest<K>(hits: impl IntoIterator<Item = (K, Hit)>) -> Option<(K, Hit)> {
    hits.into_iter()
        .fold(None, |best: Option<(K, Hit)>, (key, hit)| match &best {
            Some((_, kept)) if kept.distance <= hit.distance => best,
            _ => Some((key, hit)),
        })
}

struct Placing<'a> {
    world: Mat4,
    palette: Vec<Mat4>,
    morphs: &'a [f32],
}

impl Placing<'_> {
    fn blend(&self, joints: [u16; 4], weights: [f32; 4]) -> Mat4 {
        let mut matrix = Mat4::ZERO;
        let mut total = 0.0;
        for (joint, weight) in joints.iter().zip(weights) {
            let Some(palette) = self.palette.get(usize::from(*joint)) else {
                continue;
            };
            if weight > 0.0 {
                matrix += *palette * weight;
                total += weight;
            }
        }
        match total > 0.0 {
            true => matrix * total.recip(),
            false => self.world,
        }
    }
}
