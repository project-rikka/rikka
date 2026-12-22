use std::sync::Arc;

use glam::Vec3;
use rikka_gpu::Compute;
use rikka_model_core::NodeId;
use rikka_physics_cloth::{Cloth, ClothBuilder, Recorded};
use rikka_physics_tailor::{ClothAsset, Style};
use rikka_renderer_3d::Frame;

use crate::cloth_figures::ClothFigures;
use crate::draping::{self, DrapedVertex};
use crate::error::Result;
use crate::live_inputs::LivePose;
use crate::ticker::{MOST_TICKS, Ticks};

pub struct LiveCloth {
    compute: Compute,
    cloth: Cloth,
    figures: ClothFigures,
    fresh: bool,
}

impl LiveCloth {
    pub fn new(compute: &Compute, cloth: ClothBuilder) -> Result<LiveCloth> {
        Ok(LiveCloth {
            compute: compute.clone(),
            cloth: cloth.build(compute)?,
            figures: ClothFigures::default(),
            fresh: true,
        })
    }

    pub fn add_figure(&mut self, figure: usize, asset: Arc<ClothAsset>) -> Result<()> {
        self.remove_figure(figure)?;
        let id = self.cloth.add_figure(asset)?;
        self.figures.add(figure, id);
        Ok(())
    }

    pub fn remove_figure(&mut self, figure: usize) -> Result<()> {
        let Some(id) = self.figures.remove(figure) else {
            return Ok(());
        };
        self.cloth.remove_figure(id)?;
        Ok(())
    }

    #[must_use]
    pub fn has_figure(&self, figure: usize) -> bool {
        self.figures.id(figure).is_some()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.figures.is_empty()
    }

    pub fn set_style(&mut self, figure: usize, piece: usize, style: Style) -> Result<()> {
        let Some(id) = self.figures.id(figure) else {
            return Ok(());
        };
        self.cloth.set_style(id, piece, style)?;
        Ok(())
    }

    pub fn run(&mut self, ticks: &Ticks, pose: &mut impl LivePose) -> Result<()> {
        if std::mem::take(&mut self.fresh) || ticks.is_seek() {
            self.cloth.reset()?;
        }
        if ticks.ticks().is_empty() {
            return Ok(());
        }
        let mut batch = self.compute.batch();
        let mut recorded: [Option<Recorded>; MOST_TICKS] = Default::default();
        for (tick, slot) in ticks.ticks().iter().zip(&mut recorded) {
            let live = pose.pose(*tick);
            let inputs = self.figures.inputs(
                live.wind,
                |figure| {
                    live.figures
                        .iter()
                        .rev()
                        .find(|(key, _)| *key == figure)
                        .map(|(_, instance)| *instance)
                },
                &live.handling,
            );
            *slot = Some(self.cloth.advance_into(&mut batch, tick.clock, &inputs)?);
        }
        let ready = batch.submit()?;
        for step in recorded.into_iter().flatten() {
            self.cloth.commit(step, &ready);
        }
        Ok(())
    }

    #[must_use]
    pub fn motion(&self) -> f32 {
        self.cloth.motion()
    }

    #[must_use]
    pub fn steps(&self) -> u64 {
        self.cloth.steps()
    }

    pub fn drapes(
        &self,
        frame: &mut Frame,
        figure: usize,
    ) -> Vec<(NodeId, rikka_renderer_3d::Drape)> {
        let Some(drapes) = self
            .figures
            .id(figure)
            .and_then(|id| self.cloth.drapes(id).ok())
        else {
            return Vec::new();
        };
        draping::to_frame(frame, &drapes)
    }

    pub fn read_drapes(&self, figure: usize) -> Result<Vec<(NodeId, Vec<DrapedVertex>)>> {
        let Some(id) = self.figures.id(figure) else {
            return Ok(Vec::new());
        };
        draping::read(&self.compute, &self.cloth.drapes(id)?)
    }

    pub fn positions(&self, figures: &[usize]) -> Result<Vec<Option<Vec<Vec3>>>> {
        let entries: Vec<_> = figures
            .iter()
            .filter_map(|figure| self.figures.id(*figure))
            .collect();
        if entries.is_empty() {
            return Ok(vec![None; figures.len()]);
        }
        let mut read = self.cloth.read_positions(&entries)?.into_iter();
        Ok(figures
            .iter()
            .map(|figure| self.figures.id(*figure).and_then(|_| read.next()))
            .collect())
    }
}

impl std::fmt::Debug for LiveCloth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LiveCloth")
            .field("figures", &self.figures.len())
            .field("fresh", &self.fresh)
            .finish_non_exhaustive()
    }
}
