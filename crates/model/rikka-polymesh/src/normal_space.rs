use std::f32::consts::TAU;

use glam::Vec3;

use crate::normals::{TRIGO_THRESHOLD, acos_approx};

const SAME_NORMAL: f32 = 1.0e-4;

/// The frame of one smooth fan of corners in which a custom normal is stored as two quantized angles.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NormalSpace {
    normal: Vec3,
    reference: Vec3,
    ortho: Vec3,
    alpha: f32,
    beta: f32,
}

fn unit_to_short(value: f32) -> i16 {
    (value * f32::from(i16::MAX) + 0.5).floor() as i16
}

fn short_to_unit(value: i16) -> f32 {
    f32::from(value) / f32::from(i16::MAX)
}

impl NormalSpace {
    /// Builds the space of a fan whose first and last edge directions are `reference` and `other`,
    /// with `edges` the directions of the edges between its corners.
    #[must_use]
    pub fn define(normal: Vec3, reference: Vec3, other: Vec3, edges: &[Vec3]) -> NormalSpace {
        let reference_dot = reference.dot(normal);
        let other_dot = other.dot(normal);
        let mut space = NormalSpace {
            normal,
            ..NormalSpace::default()
        };
        if reference_dot.abs() >= TRIGO_THRESHOLD || other_dot.abs() >= TRIGO_THRESHOLD {
            return space;
        }
        space.alpha = match edges.is_empty() {
            false => {
                edges
                    .iter()
                    .map(|edge| acos_approx(edge.dot(normal)))
                    .sum::<f32>()
                    / edges.len() as f32
            }
            true => (acos_approx(reference_dot) + acos_approx(other_dot)) / 2.0,
        };
        space.reference = (reference - normal * reference_dot).normalize_or_zero();
        space.ortho = normal.cross(space.reference).normalize_or_zero();
        let projected = (other - normal * other_dot).normalize_or_zero();
        let dot = space.reference.dot(projected);
        space.beta = match dot < TRIGO_THRESHOLD {
            true => {
                let beta = acos_approx(dot);
                match space.ortho.dot(projected) < 0.0 {
                    true => TAU - beta,
                    false => beta,
                }
            }
            false => TAU,
        };
        space
    }

    /// The fan's computed normal, which an unset custom normal decodes to.
    #[must_use]
    pub fn normal(&self) -> Vec3 {
        self.normal
    }

    /// Whether the fan spans a usable angle on both axes; custom normals of other fans are not stored.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.alpha != 0.0 && self.beta != 0.0
    }

    /// Quantizes a custom normal into the space, `[0, 0]` meaning "the computed normal".
    #[must_use]
    pub fn encode(&self, custom: Vec3) -> [i16; 2] {
        if custom == Vec3::ZERO
            || (self.normal - custom).abs().max_element() <= SAME_NORMAL
            || !self.is_valid()
        {
            return [0, 0];
        }
        let cos_alpha = self.normal.dot(custom);
        let alpha = acos_approx(cos_alpha);
        let first = match alpha > self.alpha {
            true => unit_to_short(-(TAU - alpha) / (TAU - self.alpha)),
            false => unit_to_short(alpha / self.alpha),
        };
        let projected = (self.normal * -cos_alpha + custom).normalize_or_zero();
        let cos_beta = self.reference.dot(projected);
        let second = match cos_beta < TRIGO_THRESHOLD {
            true => {
                let mut beta = acos_approx(cos_beta);
                if self.ortho.dot(projected) < 0.0 {
                    beta = TAU - beta;
                }
                match beta > self.beta {
                    true => unit_to_short(-(TAU - beta) / (TAU - self.beta)),
                    false => unit_to_short(beta / self.beta),
                }
            }
            false => 0,
        };
        [first, second]
    }

    /// Restores the normal that [`NormalSpace::encode`] quantized into `data`.
    #[must_use]
    pub fn decode(&self, data: [i16; 2]) -> Vec3 {
        if data[0] == 0 || !self.is_valid() {
            return self.normal;
        }
        let alpha_factor = short_to_unit(data[0]);
        let alpha = match alpha_factor > 0.0 {
            true => self.alpha,
            false => TAU - self.alpha,
        } * alpha_factor;
        let beta_factor = short_to_unit(data[1]);
        let mut normal = self.normal * alpha.cos();
        if beta_factor == 0.0 {
            normal += self.reference * alpha.sin();
        } else {
            let beta = match beta_factor > 0.0 {
                true => self.beta,
                false => TAU - self.beta,
            } * beta_factor;
            normal += self.reference * (alpha.sin() * beta.cos());
            normal += self.ortho * (alpha.sin() * beta.sin());
        }
        normal
    }
}
