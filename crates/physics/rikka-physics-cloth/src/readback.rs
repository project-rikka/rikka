use std::collections::VecDeque;

use glam::Vec3;
use rikka_gpu::Download;
use rikka_physics_gpu::words;

use crate::cloth::Cloth;
use crate::error::{Error, Result};
use crate::figure::FigureId;

pub const READBACK_LAG: u32 = 4;
const LAG: u64 = READBACK_LAG as u64;
pub(crate) const STATS_WORDS: u64 = 1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Particle {
    pub position: Vec3,
    pub velocity: Vec3,
}

struct PendingStats {
    step: u64,
    stats: Download,
    pairs: Download,
    figures: usize,
}

impl PendingStats {
    fn resolve(self) -> Result<StepStats> {
        let pairs: Vec<u32> = words(self.pairs, 4, Error::ShortReadback)?;
        let words: Vec<u32> = words(
            self.stats,
            self.figures as u64 * STATS_WORDS * 4,
            Error::ShortReadback,
        )?;
        let movement = words
            .into_iter()
            .map(|speed| Movement {
                speed: f32::from_bits(speed),
            })
            .fold(Movement::default(), Movement::max);
        Ok(StepStats {
            step: self.step,
            movement,
            pairs: pairs[0],
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Movement {
    pub(crate) speed: f32,
}

impl Movement {
    fn max(self, other: Movement) -> Movement {
        Movement {
            speed: self.speed.max(other.speed),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct StepStats {
    step: u64,
    movement: Movement,
    pairs: u32,
}

#[derive(Default)]
pub(crate) struct StatsReadback {
    frames: VecDeque<PendingStats>,
    measured: VecDeque<StepStats>,
    reported: Movement,
    most_pairs: u32,
}

impl StatsReadback {
    fn settle_through(&mut self, step: u64) -> Result<()> {
        while let Some(frame) = self.frames.pop_front_if(|frame| frame.step <= step) {
            self.measured.push_back(frame.resolve()?);
        }
        Ok(())
    }

    pub(crate) fn push(&mut self, step: u64, stats: Download, pairs: Download, figures: usize) {
        self.frames.push_back(PendingStats {
            step,
            stats,
            pairs,
            figures,
        });
    }

    pub(crate) fn lagged(&mut self, step: u64) -> Result<Movement> {
        let Some(observed) = step.checked_sub(LAG) else {
            return Ok(Movement::default());
        };
        self.settle_through(observed)?;
        self.measured.retain(|measured| measured.step >= observed);
        let Some(measured) = self.measured.front().filter(|front| front.step == observed) else {
            return Ok(Movement::default());
        };
        self.reported = measured.movement;
        self.most_pairs = self.most_pairs.max(measured.pairs);
        Ok(measured.movement)
    }

    pub(crate) fn most_pairs(&self) -> u32 {
        self.most_pairs
    }

    pub(crate) fn history(&mut self, steps: u64) -> Result<Vec<StepStats>> {
        self.settle_through(u64::MAX)?;
        let since = steps.saturating_sub(LAG);
        Ok(self
            .measured
            .iter()
            .copied()
            .filter(|measured| measured.step >= since && measured.step < steps)
            .collect())
    }

    pub(crate) fn resume(&mut self, history: &[StepStats]) -> Result<()> {
        self.settle_through(u64::MAX)?;
        self.measured = history.iter().copied().collect();
        Ok(())
    }
}

impl Cloth {
    #[must_use]
    pub fn motion(&self) -> f32 {
        self.stats_readback.reported.speed
    }

    pub fn read_particles(&mut self, figure: FigureId) -> Result<Vec<Particle>> {
        let figure_state = self.figure(figure)?;
        let count = u64::from(figure_state.count());
        let mut batch = self.compute.batch();
        let download = batch.download_range(&figure_state.state, 0, 2 * count * 16);
        batch.submit()?;
        let floats: Vec<[f32; 4]> = words(download, 2 * count * 16, Error::ShortReadback)?;
        let (positions, velocities) = floats.split_at(count as usize);
        Ok(figure_state
            .topology
            .gpu
            .iter()
            .flatten()
            .map(|&index| Particle {
                position: Vec3::from_slice(&positions[index as usize][..3]),
                velocity: Vec3::from_slice(&velocities[index as usize][..3]),
            })
            .collect())
    }

    pub fn read_body(&self, figure: FigureId) -> Result<Vec<Vec3>> {
        let figure_state = self.figure(figure)?;
        let bytes = u64::from(figure_state.body_vertices()) * 16;
        let mut batch = self.compute.batch();
        let download =
            batch.download_range(&figure_state.state, figure_state.state_layout.held, bytes);
        batch.submit()?;
        let held: Vec<[f32; 4]> = words(download, bytes, Error::ShortReadback)?;
        Ok(held.iter().map(|at| Vec3::from_slice(&at[..3])).collect())
    }

    pub fn read_positions(&self, figures: &[FigureId]) -> Result<Vec<Vec<Vec3>>> {
        let mut batch = self.compute.batch();
        let mut downloads = Vec::with_capacity(figures.len());
        for &figure in figures {
            let figure_state = self.figure(figure)?;
            let bytes = u64::from(figure_state.count()) * 16;
            downloads.push((
                figure_state,
                batch.download_range(&figure_state.state, 0, bytes),
                bytes,
            ));
        }
        batch.submit()?;
        downloads
            .into_iter()
            .map(|(figure_state, download, bytes)| {
                let positions: Vec<[f32; 4]> = words(download, bytes, Error::ShortReadback)?;
                Ok(figure_state
                    .topology
                    .gpu
                    .iter()
                    .flatten()
                    .map(|&index| Vec3::from_slice(&positions[index as usize][..3]))
                    .collect())
            })
            .collect()
    }
}
