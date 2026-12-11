use std::ops::RangeInclusive;

use rikka_model_core::glam::{Vec2, Vec3, Vec4};
use rikka_model_core::{Material, Mesh, Model, ModelBuilder, ModelFile, Node, Submesh, Vertices};
use serde::{Deserialize, Serialize};

use animator_garment::Garment;

use crate::error::{Error, Result};

const GENERATOR: &str = "Rikka Animator";
const BOARD_COLOR: Vec4 = Vec4::new(0.9, 0.9, 0.9, 1.0);

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "shape", rename_all = "snake_case")]
pub enum BuiltinModel {
    Board(Board),
}

impl BuiltinModel {
    #[must_use]
    pub fn model(&self) -> Model {
        match self {
            Self::Board(board) => board.model(),
        }
    }

    pub fn validate(&self) -> Result<()> {
        match self {
            Self::Board(board) => board.validate(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Board {
    pub width: f32,
    pub height: f32,
}

impl Default for Board {
    fn default() -> Self {
        Self {
            width: 1.6,
            height: 0.9,
        }
    }
}

impl Board {
    pub const SIZES: RangeInclusive<f32> = 0.01..=100.0;
    pub const NODE: &'static str = "Board";
    pub const MATERIAL: &'static str = "Board";

    pub fn validate(&self) -> Result<()> {
        match Self::SIZES.contains(&self.width) && Self::SIZES.contains(&self.height) {
            true => Ok(()),
            false => Err(Error::InvalidBuiltin("board")),
        }
    }

    #[must_use]
    pub fn model(&self) -> Model {
        let half = self.width * 0.5;
        let corners = [
            (Vec3::new(-half, 0.0, 0.0), Vec2::new(0.0, 1.0)),
            (Vec3::new(half, 0.0, 0.0), Vec2::new(1.0, 1.0)),
            (Vec3::new(half, self.height, 0.0), Vec2::new(1.0, 0.0)),
            (Vec3::new(-half, self.height, 0.0), Vec2::new(0.0, 0.0)),
        ];
        let vertices = Vertices {
            positions: corners.iter().map(|(at, _)| *at).collect(),
            normals: vec![Vec3::Z; corners.len()],
            tangents: vec![Vec4::new(1.0, 0.0, 0.0, 1.0); corners.len()],
            uvs: corners.iter().map(|(_, uv)| *uv).collect(),
            ..Vertices::default()
        };
        let mut builder = ModelBuilder::new().generator(GENERATOR);
        let material = builder.add_material(
            Material::new(Self::MATERIAL)
                .base_color(BOARD_COLOR)
                .double_sided(true),
        );
        let indices = vec![0, 1, 2, 0, 2, 3];
        let mesh = builder.add_mesh(Mesh {
            vertices,
            submeshes: vec![Submesh {
                name: Self::MATERIAL.to_owned(),
                first_index: 0,
                index_count: indices.len() as u32,
                material: Some(material),
                bounds: Default::default(),
            }],
            indices,
            ..Mesh::new(Self::NODE)
        });
        builder.add_node(Node::new(Self::NODE).mesh(mesh));
        builder.finish().expect("a board is a valid model")
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum PropSource {
    File(ModelFile),
    Builtin(BuiltinModel),
    Garment(Garment),
}

impl PropSource {
    #[must_use]
    pub fn file(&self) -> Option<&ModelFile> {
        match self {
            Self::File(file) => Some(file),
            Self::Garment(garment) => Some(&garment.model),
            Self::Builtin(_) => None,
        }
    }

    #[must_use]
    pub fn builtin(&self) -> Option<&BuiltinModel> {
        match self {
            Self::Builtin(builtin) => Some(builtin),
            Self::File(_) | Self::Garment(_) => None,
        }
    }

    #[must_use]
    pub fn garment(&self) -> Option<&Garment> {
        match self {
            Self::Garment(garment) => Some(garment),
            Self::File(_) | Self::Builtin(_) => None,
        }
    }
}
