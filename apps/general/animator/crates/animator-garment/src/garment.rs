use std::sync::Arc;

use rikka_model_core::glam::Vec3;
use rikka_model_core::{Model, ModelFile};
use serde::{Deserialize, Serialize};

use crate::drape::Drape;
use crate::error::{Error, Result};
use crate::extract::{Extraction, extract_named};
use crate::shape::{Shape, ShapeFile};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Origin {
    #[default]
    TakenOff,
    Copied,
}

impl Origin {
    #[must_use]
    pub fn is_taken_off(&self) -> bool {
        *self == Self::TakenOff
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Garment {
    pub model: ModelFile,
    pub materials: Vec<String>,
    pub drape: Drape,
    pub origin: Origin,
    pub hang: Option<Vec3>,
    pub shape: Option<Arc<Shape>>,
}

#[derive(Debug)]
pub struct Dressed {
    pub rest: Model,
    pub shown: Model,
}

impl Garment {
    pub fn validate(&self) -> Result<()> {
        if self.materials.is_empty()
            || self
                .materials
                .iter()
                .any(|material| material.trim().is_empty())
        {
            return Err(Error::Unnamed);
        }
        if self.hang.is_some_and(|hang| !hang.is_finite()) {
            return Err(Error::InvalidHang);
        }
        self.drape.validate()
    }

    pub fn dressed(&self, figure: &Model) -> Result<Dressed> {
        let Extraction { model: rest, .. } = extract_named(figure, &self.materials)?;
        let mut shown = rest.clone();
        if let Some(shape) = &self.shape {
            shape.apply(&mut shown)?;
        }
        Ok(Dressed { rest, shown })
    }

    #[must_use]
    pub fn settled(&self, shape: Shape) -> Garment {
        Garment {
            shape: Some(Arc::new(shape)),
            ..self.clone()
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GarmentFile {
    materials: Vec<String>,
    drape: Drape,
    #[serde(default, skip_serializing_if = "Origin::is_taken_off")]
    origin: Origin,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hang: Option<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    shape: Option<ShapeFile>,
}

impl GarmentFile {
    #[must_use]
    pub fn from_garment(garment: &Garment) -> Self {
        Self {
            materials: garment.materials.clone(),
            drape: garment.drape,
            origin: garment.origin,
            hang: garment.hang.map(|hang| hang.to_array()),
            shape: garment.shape.as_deref().map(ShapeFile::from_shape),
        }
    }

    pub fn garment(self, model: ModelFile) -> Result<Garment> {
        let garment = Garment {
            model,
            materials: self.materials,
            drape: self.drape,
            origin: self.origin,
            hang: self.hang.map(Vec3::from_array),
            shape: self
                .shape
                .map(|shape| shape.shape().map(Arc::new))
                .transpose()?,
        };
        garment.validate()?;
        Ok(garment)
    }
}
