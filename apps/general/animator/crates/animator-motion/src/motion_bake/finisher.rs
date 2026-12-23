use std::panic::{self, AssertUnwindSafe};
use std::sync::Arc;

use animator_body::Body;
use animator_fit::Physique;
use rikka_model_core::glam::Vec3;

use super::bakery::Bakery;
use super::progress::Progress;
use super::{Slot, land};
use crate::jiggle::Jiggles;
use crate::motion::HumanMotion;
use crate::tuning::CHUNK_FRAMES;

const PIECE_CHUNKS: usize = 16;

pub(super) struct Finisher {
    pub(super) body: Arc<Body>,
    pub(super) physique: Option<Arc<Physique>>,
    pub(super) motion: HumanMotion,
    pub(super) eyes: Arc<[Vec3]>,
    pub(super) from: u32,
    pub(super) jiggles: Jiggles,
    pub(super) slots: Vec<Arc<Slot>>,
    pub(super) progress: Arc<Progress>,
}

impl Finisher {
    pub(super) fn run(mut self) {
        if panic::catch_unwind(AssertUnwindSafe(|| self.pieces())).is_err() {
            super::fail(&self.slots, &self.progress);
        }
    }

    fn pieces(&mut self) {
        let bakery = Bakery {
            body: &self.body,
            physique: self.physique.as_deref(),
            motion: &self.motion,
            eyes: &self.eyes,
        };
        let length = self.eyes.len() as u32;
        let mut start = self.from;
        for piece in 0..self.slots.len().div_ceil(PIECE_CHUNKS) {
            let slots = &self.slots[piece * PIECE_CHUNKS..];
            if slots.iter().all(|slot| Arc::strong_count(slot) == 1) {
                return;
            }
            let end = (start + PIECE_CHUNKS as u32 * CHUNK_FRAMES).min(length);
            land(slots, bakery.bake(start..end, &mut self.jiggles));
            self.progress.advance();
            start = end;
        }
    }
}
