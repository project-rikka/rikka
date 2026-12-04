use glam::{Vec2, Vec3};

use crate::aabb::Aabb;
use crate::bvh::{Bvh, BvhBuilder, Candidate};
use crate::closest::closest_point_on_segment;
use crate::error::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SegmentNearest {
    pub segment: u32,
    pub point: Vec3,
    pub parameter: f32,
    pub distance: f32,
}

impl Candidate for SegmentNearest {
    fn distance(&self) -> f32 {
        self.distance
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SegmentRayNearest {
    pub segment: u32,
    pub point: Vec3,
    pub parameter: f32,
    pub ray_distance: f32,
    pub distance: f32,
}

impl Candidate for SegmentRayNearest {
    fn distance(&self) -> f32 {
        self.distance
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SegmentScreenNearest {
    pub segment: u32,
    pub parameter: f32,
    pub screen_point: Vec2,
    pub distance: f32,
}

impl Candidate for SegmentScreenNearest {
    fn distance(&self) -> f32 {
        self.distance
    }
}

#[derive(Debug, Clone)]
pub struct SegmentBvh {
    bvh: Bvh,
    positions: Vec<Vec3>,
    segments: Vec<[u32; 2]>,
}

impl SegmentBvh {
    pub fn new(positions: Vec<Vec3>, segments: Vec<[u32; 2]>) -> Result<Self> {
        Self::with_builder(positions, segments, Bvh::builder())
    }

    pub fn with_builder(
        positions: Vec<Vec3>,
        segments: Vec<[u32; 2]>,
        builder: BvhBuilder,
    ) -> Result<Self> {
        if u32::try_from(segments.len()).is_err() {
            return Err(Error::TooManyElements {
                count: segments.len(),
            });
        }
        for (element, segment) in segments.iter().enumerate() {
            if let Some(&index) = segment
                .iter()
                .find(|&&index| index as usize >= positions.len())
            {
                return Err(Error::IndexOutOfRange {
                    element,
                    index,
                    len: positions.len(),
                });
            }
        }
        let bounds = segment_bounds(&positions, &segments);
        Ok(Self {
            bvh: builder.build(&bounds),
            positions,
            segments,
        })
    }

    pub fn bvh(&self) -> &Bvh {
        &self.bvh
    }

    pub fn positions(&self) -> &[Vec3] {
        &self.positions
    }

    pub fn segments(&self) -> &[[u32; 2]] {
        &self.segments
    }

    pub fn len(&self) -> usize {
        self.segments.len()
    }

    pub fn is_empty(&self) -> bool {
        self.segments.is_empty()
    }

    pub fn segment(&self, segment: u32) -> [Vec3; 2] {
        self.segments[segment as usize].map(|index| self.positions[index as usize])
    }

    pub fn patch(&mut self, positions: &[(u32, Vec3)], refit: &[u32]) -> Result<()> {
        let len = self.positions.len();
        for (element, &(index, _)) in positions.iter().enumerate() {
            if index as usize >= len {
                return Err(Error::IndexOutOfRange {
                    element,
                    index,
                    len,
                });
            }
        }
        if let Some((element, &index)) = refit
            .iter()
            .enumerate()
            .find(|(_, index)| **index as usize >= self.segments.len())
        {
            return Err(Error::IndexOutOfRange {
                element,
                index,
                len: self.segments.len(),
            });
        }
        for &(index, position) in positions {
            self.positions[index as usize] = position;
        }
        let positions = &self.positions;
        let segments = &self.segments;
        self.bvh.refit_primitives(refit.iter().map(|&segment| {
            let [start, end] = segments[segment as usize];
            (
                segment,
                Aabb::from_segment(positions[start as usize], positions[end as usize]),
            )
        }));
        Ok(())
    }

    pub fn nearest_to_point(&self, point: Vec3, max_distance: f32) -> Option<SegmentNearest> {
        self.bvh
            .nearest_to_point(point, max_distance, |segment, limit| {
                let [start, end] = self.segment(segment);
                let closest = closest_point_on_segment(point, start, end);
                let distance = closest.point.distance(point);
                (distance <= limit).then_some(SegmentNearest {
                    segment,
                    point: closest.point,
                    parameter: closest.parameter,
                    distance,
                })
            })
    }
}

fn segment_bounds(positions: &[Vec3], segments: &[[u32; 2]]) -> Vec<Aabb> {
    segments
        .iter()
        .map(|&[start, end]| Aabb::from_segment(positions[start as usize], positions[end as usize]))
        .collect()
}
