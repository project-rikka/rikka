use glam::Vec3;

use crate::array::Array;
use crate::reference::ElementRef;

/// How strongly every point follows the bones. Rows are sorted by bone and hold no zero.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Weights {
    /// The bones `bones` counts through.
    pub joints: Vec<ElementRef>,
    /// The first influence of every point, and the number of influences.
    pub offsets: Array<u32>,
    pub bones: Array<u16>,
    pub values: Array<f32>,
}

impl Weights {
    /// Collects rows of joint and weight, sorting them and dropping zeros.
    #[must_use]
    pub fn from_rows(
        joints: Vec<ElementRef>,
        rows: impl IntoIterator<Item = Vec<(u16, f32)>>,
    ) -> Weights {
        let mut offsets = vec![0];
        let mut bones = Vec::new();
        let mut values = Vec::new();
        for mut row in rows {
            row.retain(|(_, weight)| *weight != 0.0);
            row.sort_by_key(|(joint, _)| *joint);
            for (joint, weight) in row {
                match bones.last() == Some(&joint) && offsets.last() != Some(&(bones.len() as u32))
                {
                    true => *values.last_mut().expect("rows have values") += weight,
                    false => {
                        bones.push(joint);
                        values.push(weight);
                    }
                }
            }
            offsets.push(bones.len() as u32);
        }
        Weights {
            joints,
            offsets: Array::from(offsets),
            bones: Array::from(bones),
            values: Array::from(values),
        }
    }

    pub(crate) fn retain_joints(&mut self, keep: &[bool]) {
        let mut kept = 0;
        let renumbered: Vec<Option<u16>> = keep
            .iter()
            .map(|&keep| {
                keep.then(|| {
                    kept += 1;
                    kept - 1
                })
            })
            .collect();
        let rows: Vec<Vec<(u16, f32)>> = (0..self.offsets.len().saturating_sub(1))
            .map(|point| {
                self.row(point)
                    .filter_map(|(joint, weight)| {
                        Some((renumbered.get(joint as usize).copied()??, weight))
                    })
                    .collect()
            })
            .collect();
        let joints = std::mem::take(&mut self.joints)
            .into_iter()
            .zip(keep)
            .filter_map(|(joint, keep)| keep.then_some(joint))
            .collect();
        *self = Weights::from_rows(joints, rows);
    }

    pub fn row(&self, point: usize) -> impl ExactSizeIterator<Item = (u16, f32)> + '_ {
        let range = self.offsets[point] as usize..self.offsets[point + 1] as usize;
        range.map(|at| (self.bones[at], self.values[at]))
    }
}

/// How a point blends its bones.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Skinning {
    #[default]
    Linear = 0,
    DualQuaternion = 1,
    /// Blends rotations about a centre, as SDEF does in PMX.
    Spherical = 2,
}

impl Skinning {
    #[must_use]
    pub fn from_code(code: u8) -> Option<Skinning> {
        match code {
            0 => Some(Self::Linear),
            1 => Some(Self::DualQuaternion),
            2 => Some(Self::Spherical),
            _ => None,
        }
    }
}

/// The centres and radii of points that blend spherically, by point id.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spherical {
    pub points: Array<u32>,
    pub centers: Array<Vec3>,
    pub first_radii: Array<Vec3>,
    pub second_radii: Array<Vec3>,
}
