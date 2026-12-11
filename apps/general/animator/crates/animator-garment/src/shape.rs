use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use rikka_model_core::glam::{Vec3, Vec4};
use rikka_model_core::{Mesh, Model};
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

const POSITION_BYTES: usize = 12;
const NORMAL_BYTES: usize = 6;
const TANGENT_BYTES: usize = 8;
const VERTEX_BYTES: usize = POSITION_BYTES + NORMAL_BYTES + TANGENT_BYTES;
const SNORM: f32 = i16::MAX as f32;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shape {
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub tangents: Vec<Vec4>,
}

impl Shape {
    #[must_use]
    pub fn len(&self) -> usize {
        self.positions.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.positions.is_empty()
    }

    pub fn apply(&self, model: &mut Model) -> Result<()> {
        let mesh = garment_mesh(model)?;
        let wanted = mesh.vertices.len();
        if self.len() != wanted || self.normals.len() != wanted || self.tangents.len() != wanted {
            return Err(Error::ShapeSize {
                held: self.len(),
                wanted,
            });
        }
        mesh.vertices.positions.clone_from(&self.positions);
        mesh.vertices.normals.clone_from(&self.normals);
        mesh.vertices.tangents.clone_from(&self.tangents);
        mesh.submeshes
            .iter_mut()
            .for_each(|submesh| submesh.bounds = Default::default());
        mesh.finalize();
        Ok(())
    }

    #[must_use]
    pub fn of(model: &Model) -> Option<Shape> {
        let mesh = model.meshes.first()?;
        Some(Shape {
            positions: mesh.vertices.positions.clone(),
            normals: mesh.vertices.normals.clone(),
            tangents: mesh.vertices.tangents.clone(),
        })
    }

    fn encode(&self) -> String {
        let mut bytes = Vec::with_capacity(self.len() * VERTEX_BYTES);
        for ((position, normal), tangent) in
            self.positions.iter().zip(&self.normals).zip(&self.tangents)
        {
            for value in position.to_array() {
                bytes.extend(value.to_le_bytes());
            }
            for value in normal.to_array().into_iter().chain(tangent.to_array()) {
                bytes.extend(snorm(value).to_le_bytes());
            }
        }
        STANDARD.encode(bytes)
    }

    fn decode(vertices: usize, data: &str) -> Result<Shape> {
        let bytes = STANDARD.decode(data).map_err(|_| Error::DamagedShape)?;
        if bytes.len() != vertices * VERTEX_BYTES {
            return Err(Error::DamagedShape);
        }
        let mut shape = Shape {
            positions: Vec::with_capacity(vertices),
            normals: Vec::with_capacity(vertices),
            tangents: Vec::with_capacity(vertices),
        };
        for vertex in bytes.as_chunks::<VERTEX_BYTES>().0 {
            let (position, directions) = vertex.split_at(POSITION_BYTES);
            let floats: Vec<f32> = position
                .as_chunks::<4>()
                .0
                .iter()
                .map(|word| f32::from_le_bytes(*word))
                .collect();
            let units: Vec<f32> = directions
                .as_chunks::<2>()
                .0
                .iter()
                .map(|word| f32::from(i16::from_le_bytes(*word)) / SNORM)
                .collect();
            let position = Vec3::from_slice(&floats);
            if !position.is_finite() {
                return Err(Error::DamagedShape);
            }
            shape.positions.push(position);
            shape
                .normals
                .push(Vec3::from_slice(&units[0..3]).normalize_or_zero());
            let tangent = Vec3::from_slice(&units[3..6]).normalize_or_zero();
            shape.tangents.push(tangent.extend(units[6].signum()));
        }
        Ok(shape)
    }
}

fn snorm(value: f32) -> i16 {
    (value.clamp(-1.0, 1.0) * SNORM).round() as i16
}

pub(crate) fn garment_mesh(model: &mut Model) -> Result<&mut Mesh> {
    match model.meshes.as_mut_slice() {
        [mesh] => Ok(mesh),
        _ => Err(Error::Empty),
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShapeFile {
    vertices: usize,
    data: String,
}

impl ShapeFile {
    #[must_use]
    pub fn from_shape(shape: &Shape) -> Self {
        Self {
            vertices: shape.len(),
            data: shape.encode(),
        }
    }

    pub fn shape(&self) -> Result<Shape> {
        Shape::decode(self.vertices, &self.data)
    }
}
