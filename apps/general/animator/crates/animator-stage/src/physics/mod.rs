mod bones;
mod cloth_assets;
mod physics_error;
mod posing;
mod stillness;

use std::sync::Arc;
use std::time::Instant;

use animator_cast::FigureId;
use rikka_gpu::Compute;
use rikka_model::NodeId;
use rikka_model::glam::Vec3;
use rikka_model::mmd::FRAMES_PER_SECOND;
use rikka_physics::{ClothBuilder, LiveCloth, Pace, Step, Ticker};
use rikka_physics_tailor::{Budget, ClothAsset, Quality, Wind};
use rikka_renderer_3d::{Drape, Frame};

use super::actor::Actor;
use super::holding::{ClothSnapshot, FigureParticles, Performer};
use bones::Bones;
pub(crate) use cloth_assets::Wanted;
use cloth_assets::{ClothAssets, Fit};
pub(crate) use physics_error::PhysicsError;
pub(crate) use posing::animate_actors;
use posing::{Posing, performers};
use stillness::Stillness;

const GRAVITY: Vec3 = Vec3::new(0.0, -rikka_physics_bones::REFERENCE_GRAVITY, 0.0);
pub(crate) const FLOOR: f32 = 0.0;
const RATE: f32 = 60.0;
const LEAP: f32 = 1.0;
const LEAD_IN: f32 = 2.0;
const LEAD_STEP: f32 = 1.0 / FRAMES_PER_SECOND;

#[derive(Clone, Debug)]
pub(crate) struct ClothScene {
    pub cloth: ClothBuilder,
    pub assets: Vec<(FigureId, Arc<ClothAsset>)>,
}

impl ClothScene {
    pub(crate) fn cloth_asset(&self, figure: FigureId) -> Option<&Arc<ClothAsset>> {
        self.assets
            .iter()
            .find(|(candidate, _)| *candidate == figure)
            .map(|(_, cloth_asset)| cloth_asset)
    }

    pub(crate) fn same_as(&self, other: &ClothScene) -> bool {
        self.cloth == other.cloth
            && self.assets.len() == other.assets.len()
            && self
                .assets
                .iter()
                .zip(&other.assets)
                .all(|((one, cloth_asset), (two, other))| {
                    one == two && Arc::ptr_eq(cloth_asset, other)
                })
    }
}

#[derive(Debug)]
pub(super) struct StepOutput {
    pub(super) error: Option<PhysicsError>,
    pub(super) cloth_changed: bool,
    pub(super) shown: f32,
}

pub(super) struct Simulation {
    enabled: bool,
    stale: bool,
    quality: Quality,
    live: Option<LiveCloth>,
    broken: bool,
    assets: ClothAssets,
    bones: Bones,
    bones_broken: bool,
    ticker: Ticker,
    stillness: Stillness,
    fabric_step: Option<u64>,
}

impl Simulation {
    pub(super) fn new(enabled: bool) -> Self {
        Self {
            enabled,
            stale: true,
            quality: Quality::High,
            live: None,
            broken: false,
            assets: ClothAssets::default(),
            bones: Bones::default(),
            bones_broken: false,
            ticker: Ticker::new(RATE),
            stillness: Stillness::default(),
            fabric_step: None,
        }
    }

    pub(super) fn replicate(&self) -> Self {
        Self {
            quality: self.quality,
            assets: self.assets.replicate(),
            ..Self::new(self.enabled)
        }
    }

    pub(super) fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub(super) fn is_clothed(&self) -> bool {
        self.enabled && self.live.is_some() && self.assets.all().next().is_some()
    }

    pub(super) fn set_mode(&mut self, enabled: bool) -> bool {
        if self.enabled == enabled {
            return false;
        }
        self.enabled = enabled;
        self.stale = true;
        self.bones_broken = false;
        self.drop_live_cloth();
        true
    }

    pub(super) fn set_quality(&mut self, quality: Quality) -> bool {
        if self.quality == quality {
            return false;
        }
        self.quality = quality;
        self.drop_live_cloth();
        true
    }

    pub(super) fn budget(&self) -> Budget {
        Budget::from(self.quality)
    }

    pub(crate) fn cloth(&self) -> ClothBuilder {
        ClothBuilder::default()
            .gravity(GRAVITY)
            .floor(FLOOR)
            .rate(RATE)
            .quality(self.quality)
    }

    fn drop_live_cloth(&mut self) {
        self.live = None;
        self.broken = false;
        self.stillness.wake();
    }

    pub(super) fn recast(&mut self) {
        self.stale = true;
        self.bones_broken = false;
    }

    pub(super) fn restart(&mut self) {
        self.ticker.restart();
        self.broken = false;
        self.bones_broken = false;
        self.stillness.wake();
    }

    pub(super) fn wake(&mut self) {
        self.stillness.wake();
    }

    pub(super) fn is_restless(&self) -> bool {
        let moving =
            self.live.as_ref().is_some_and(|live| !live.is_empty()) || !self.bones.is_empty();
        self.enabled && (self.assets.is_busy() || moving && !self.stillness.is_settled())
    }

    pub(super) fn want(&mut self, wanted: Wanted<'_>) -> Result<(), PhysicsError> {
        if !self.enabled {
            return Ok(());
        }
        let budget = self.budget();
        self.assets.want(wanted, budget)
    }

    pub(super) fn wait_for_cloth_assets(&mut self) {
        self.assets.wait();
    }

    pub(super) fn has_cloth_asset(&self, figure: FigureId) -> bool {
        self.assets.holds(figure)
    }

    pub(super) fn forget(&mut self, figure: FigureId) {
        self.assets.forget(figure);
        if let Some(live) = &mut self.live
            && live.remove_figure(figure.slot()).is_err()
        {
            self.drop_live_cloth();
        }
    }

    pub(super) fn cloth_scene(&self) -> Option<ClothScene> {
        if !self.enabled {
            return None;
        }
        let mut assets: Vec<(FigureId, Arc<ClothAsset>)> = self
            .assets
            .all()
            .map(|(figure, asset)| (figure, Arc::clone(&asset.cloth_asset)))
            .collect();
        assets.sort_by_key(|(figure, _)| *figure);
        Some(ClothScene {
            cloth: self.cloth(),
            assets,
        })
    }

    pub(super) fn lead_in(&self, time: f32, actors: &[Actor]) -> Vec<f32> {
        let continues = self
            .ticker
            .followed()
            .is_some_and(|followed| (0.0..=LEAP).contains(&(time - followed)));
        let simulates = self.enabled
            && (self.assets.all().next().is_some() || actors.iter().any(Actor::simulates_bones));
        if continues || !simulates {
            return vec![time];
        }
        let start = (time - LEAD_IN).max(0.0);
        let steps = ((time - start) / LEAD_STEP).ceil() as usize;
        (0..steps)
            .map(|step| start + step as f32 * LEAD_STEP)
            .chain([time])
            .collect()
    }

    pub(super) fn step(
        &mut self,
        actors: &mut [Actor],
        compute: rikka_renderer::Result<Compute>,
        input: StepInput,
    ) -> StepOutput {
        let StepInput {
            time,
            running,
            now,
            stepping,
            wind,
        } = input;
        let mut output = StepOutput {
            error: None,
            cloth_changed: false,
            shown: time,
        };
        if std::mem::take(&mut self.stale) {
            for actor in actors.iter_mut() {
                actor.rested = false;
            }
            self.stillness.wake();
        }
        animate_actors(actors, time);
        let idle = self.stillness.elapsed(now);
        if !self.enabled {
            self.bones.release(actors);
            return output;
        }
        for (figure, fitted) in self.assets.collect() {
            output.cloth_changed = true;
            self.broken = false;
            self.fabric_step = None;
            self.stillness.wake();
            let applied = match fitted {
                Ok(fit) => self.apply_fit(figure, fit),
                Err(error) => Err(error),
            };
            if let Err(error) = applied {
                output.error = Some(error);
            }
        }
        self.sync_bones(actors, &mut output);
        let cloth = stepping
            && match self.build_live_cloth(compute) {
                Ok(()) => true,
                Err(error) => {
                    output.error = Some(error);
                    self.broken = true;
                    false
                }
            };
        let live = self.live.as_mut().filter(|live| cloth && !live.is_empty());
        if live.is_none() && self.bones.is_empty() {
            return output;
        }
        let pace = match running {
            true => Pace::Playing,
            false => Pace::Stopped { idle },
        };
        let ticks = self.ticker.follow(time, pace);
        let mut posing = Posing {
            actors,
            assets: &self.assets,
            bones: &mut self.bones,
            wind,
            posed: time,
            seeking: ticks.is_seek(),
            failure: None,
        };
        let ran = match live {
            Some(live) => live.run(&ticks, &mut posing).map(|()| live.motion()),
            None => {
                for tick in ticks.ticks() {
                    posing.advance(*tick);
                }
                Ok(0.0)
            }
        };
        let shown = match ran {
            Ok(_) => self.ticker.posed().unwrap_or(time),
            Err(_) => time,
        };
        posing.animate_to(shown);
        let failure = posing.failure.take();
        output.shown = shown;
        match ran {
            Ok(cloth_motion) => match ticks.step() {
                Step::Advance(_) if !running => self
                    .stillness
                    .watch(cloth_motion.max(self.bones.motion()), idle),
                _ => self.stillness.wake(),
            },
            Err(error) => {
                output.error = Some(error.into());
                self.live = None;
                self.broken = true;
            }
        }
        if let Some(error) = failure {
            output.error = Some(error);
            self.bones_broken = true;
            self.bones.release(actors);
        }
        output
    }

    fn sync_bones(&mut self, actors: &mut [Actor], output: &mut StepOutput) {
        if self.bones_broken {
            self.bones.release(actors);
            return;
        }
        match self.bones.sync(actors, RATE) {
            Ok(true) => self.stillness.wake(),
            Ok(false) => {}
            Err(error) => {
                output.error = Some(error);
                self.bones_broken = true;
                self.bones.release(actors);
            }
        }
    }

    pub(super) fn performers<'a>(&'a self, actors: &'a [Actor]) -> Vec<Performer<'a>> {
        performers(actors, &self.assets, self.enabled)
    }

    pub(super) fn cloth_snapshot(
        &mut self,
        actors: &[Actor],
    ) -> Result<Option<ClothSnapshot>, PhysicsError> {
        let Some(live) = self.live.as_ref().filter(|_| self.enabled) else {
            return Ok(None);
        };
        let steps = live.steps();
        if self.fabric_step == Some(steps) {
            return Ok(None);
        }
        self.fabric_step = Some(steps);
        let actors_with_assets: Vec<_> = actors
            .iter()
            .filter_map(|actor| Some((actor, self.assets.current(actor.id)?)))
            .collect();
        let slots: Vec<usize> = actors_with_assets
            .iter()
            .map(|(actor, _)| actor.id.slot())
            .collect();
        let read = live.positions(&slots)?;
        let figures = actors_with_assets
            .into_iter()
            .zip(read)
            .filter_map(|((actor, asset), positions)| {
                Some(FigureParticles {
                    id: actor.id,
                    name: actor.name.clone(),
                    cloth_asset: Arc::clone(&asset.cloth_asset),
                    positions: positions?,
                })
            })
            .collect();
        Ok(Some(ClothSnapshot { figures }))
    }

    fn apply_fit(&mut self, figure: FigureId, fit: Fit) -> Result<(), PhysicsError> {
        let (Some(live), Some(asset)) = (&mut self.live, self.assets.current(figure)) else {
            return Ok(());
        };
        let slot = figure.slot();
        match fit {
            _ if asset.cloth_asset.pieces.is_empty() => live.remove_figure(slot),
            Fit::Cut => live.add_figure(slot, Arc::clone(&asset.cloth_asset)),
            Fit::Restyled(styles) if live.has_figure(slot) => styles
                .into_iter()
                .try_for_each(|(piece, style)| live.set_style(slot, piece, style)),
            Fit::Restyled(_) => live.add_figure(slot, Arc::clone(&asset.cloth_asset)),
        }?;
        Ok(())
    }

    fn build_live_cloth(
        &mut self,
        compute: rikka_renderer::Result<Compute>,
    ) -> Result<(), PhysicsError> {
        if self.live.is_some() || self.broken || self.assets.all().next().is_none() {
            return Ok(());
        }
        let compute = compute.map_err(PhysicsError::Compute)?;
        let mut live = LiveCloth::new(&compute, self.cloth())?;
        for (figure, asset) in self.assets.all() {
            live.add_figure(figure.slot(), Arc::clone(&asset.cloth_asset))?;
        }
        self.live = Some(live);
        Ok(())
    }

    pub(super) fn drapes(&self, frame: &mut Frame, figure: FigureId) -> Vec<(NodeId, Drape)> {
        match &self.live {
            Some(live) if self.enabled => live.drapes(frame, figure.slot()),
            _ => Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct StepInput {
    pub(super) time: f32,
    pub(super) running: bool,
    pub(super) now: Instant,
    pub(super) stepping: bool,
    pub(super) wind: Wind,
}

impl std::fmt::Debug for Simulation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Simulation")
            .field("enabled", &self.enabled)
            .field("quality", &self.quality)
            .field("live", &self.live)
            .field("assets", &self.assets)
            .finish_non_exhaustive()
    }
}
