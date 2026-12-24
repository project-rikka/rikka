use glam::Vec2;

use crate::coordinates::Conversion;
use crate::error::{Error, Result};
use crate::mesh::MorphTarget;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct UvSet {
    pub name: String,
    pub uvs: Vec<Vec2>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AllInfluences {
    offsets: Vec<u32>,
    joints: Vec<u16>,
    weights: Vec<f32>,
}

impl AllInfluences {
    #[must_use]
    pub fn len(&self) -> usize {
        self.offsets.len().saturating_sub(1)
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn push(&mut self, row: impl IntoIterator<Item = (u16, f32)>) {
        if self.offsets.is_empty() {
            self.offsets.push(0);
        }
        for (joint, weight) in row {
            self.joints.push(joint);
            self.weights.push(weight);
        }
        self.offsets.push(self.joints.len() as u32);
    }

    pub fn row(&self, vertex: usize) -> impl ExactSizeIterator<Item = (u16, f32)> + '_ {
        let range = match (self.offsets.get(vertex), self.offsets.get(vertex + 1)) {
            (Some(&start), Some(&end)) => start as usize..end as usize,
            _ => 0..0,
        };
        range.map(|at| (self.joints[at], self.weights[at]))
    }

    #[must_use]
    pub fn widest(&self) -> usize {
        self.offsets
            .windows(2)
            .map(|pair| (pair[1] - pair[0]) as usize)
            .max()
            .unwrap_or(0)
    }
}

#[derive(Clone, Debug, Default)]
pub struct BetweenTarget {
    pub target: u32,
    pub weight: f32,
    pub shape: MorphTarget,
}

#[derive(Clone, Debug, Default)]
pub struct MeshDetail {
    pub uv_name: String,
    pub uv_sets: Vec<UvSet>,
    pub influences: AllInfluences,
    pub betweens: Vec<BetweenTarget>,
}

impl MeshDetail {
    pub(crate) fn convert(&mut self, conversion: &Conversion) {
        for between in &mut self.betweens {
            between.shape.convert(conversion);
        }
    }

    pub(crate) fn validate(&self, mesh: &str, vertices: usize, targets: usize) -> Result<()> {
        let invalid = |reason: String| Err(Error::Invalid(format!("mesh \"{mesh}\": {reason}")));
        if let Some(set) = self.uv_sets.iter().find(|set| set.uvs.len() != vertices) {
            return invalid(format!(
                "UV set \"{}\" has {} values for {vertices} vertices",
                set.name,
                set.uvs.len()
            ));
        }
        if !self.influences.is_empty() && self.influences.len() != vertices {
            return invalid(format!(
                "{} influence rows for {vertices} vertices",
                self.influences.len()
            ));
        }
        for between in &self.betweens {
            if between.target as usize >= targets {
                return invalid(format!("in-between of missing target {}", between.target));
            }
            between.shape.validate(mesh, vertices)?;
        }
        Ok(())
    }
}
