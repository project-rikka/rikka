use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Instant;

use animator_cast::{FigureId, PropId, frame_of};
use animator_fluid::Wetness;
use animator_prop::{Anchor, Holder};
use animator_wind::WindMotion;
use rikka_model::glam::{Mat4, Vec3};
use rikka_model_gpu::{GpuModel, Prepared, UploadOptions};
use rikka_physics::{Bake, FigureKey, Playback, ProgressCallback, SceneFrame, SceneSource};
use rikka_renderer::{Gpu, Renderer, Uploads};
use rikka_renderer_3d::{Camera, DEFAULT_LAYERS, DEFAULT_LIGHT_CHANNELS, Frame, Outline};
use rikka_types::PixelSize;
use rikka_viewport::SceneCtx;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::actor::Actor;
use crate::capture::PendingCapture;
use crate::dressing::{Dressees, Dressing, Moment, Player, ScreenScene};
use crate::garments::Settling;
use crate::pacer::Pacer;
use crate::physics::{Simulation, StepInput, Wanted};
use crate::picking::{Pick, PickSubject, Picker};
use crate::pour::{CastMember, LiquidScene, step_of};
use crate::props::{PropActor, dressed_props, holder_world};
use crate::scene::Scene;
use crate::{Drafts, EmitterMarks, Hearing, Input, LightMarks, Outputs, Published, StageError};

const LONGEST_STEP: f32 = 0.25;
const FIGURE_CHANNELS: usize = 31;
pub(crate) const FIGURE_LAYERS: u32 = DEFAULT_LAYERS | animator_look::FIGURE_LAYER;

fn figure_channel(at: usize) -> u32 {
    1 << (1 + at % FIGURE_CHANNELS)
}

pub struct Draft {
    input: Input,
    now: Instant,
    size: PixelSize,
    aspect: f32,
    uploads: Uploads,
    staged: Staged,
}

enum Staged {
    Deferred,
    Posed(Box<Posed>),
    Idle,
}

struct Posed {
    camera: Camera,
    framing: Framing,
    time: f32,
    playing: bool,
    size: PixelSize,
    through: Option<PropId>,
    poured: Option<SceneFrame>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Framing {
    Picture,
    Panorama { centre: Vec3 },
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Viewpoint {
    pub(super) camera: Camera,
    pub(super) framing: Framing,
}

impl std::fmt::Debug for Draft {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Draft")
            .field("size", &self.size)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Default)]
pub(super) struct Seen {
    revision: u64,
    wind: Arc<WindMotion>,
    drafts: Drafts,
    physics: Option<bool>,
    restarts: u64,
    recomputes: u64,
    paused: bool,
}

pub struct Render {
    pub(super) actors: Vec<Actor>,
    pub(super) gpus: FxHashMap<FigureId, GpuModel>,
    pub(super) prepared: FxHashMap<FigureId, Prepared>,
    pub(super) simulation: Simulation,
    pub(super) dressing: Dressing,
    pub(super) liquid: Playback,
    pub(super) liquid_scene: Arc<LiquidScene>,
    pub(super) pacer: Pacer,
    pub(super) captures: VecDeque<PendingCapture>,
    pub(super) posed_at: Option<f32>,
    pub(super) drawn_at: Option<f32>,
    pub(super) size: PixelSize,
    pub(super) dirty: bool,
    pub(super) seen: Seen,
    pub(super) errors: Vec<StageError>,
    pub(super) notify: Option<ProgressCallback>,
    pub(super) outputs: Outputs,
    pub(super) unloadable: FxHashSet<FigureId>,
    pub(super) props: Vec<PropActor>,
    pub(super) prop_gpus: FxHashMap<PropId, GpuModel>,
    pub(super) prop_prepared: FxHashMap<PropId, Prepared>,
    pub(super) unloadable_props: FxHashSet<PropId>,
    pub(super) hearing: Option<Hearing>,
    pub(super) settling: Settling,
    pub(super) picks: Vec<Pick>,
    pub(super) picker: Option<Picker>,
}

impl Render {
    pub fn new(physics: bool, dressing: Dressing) -> Self {
        Self {
            actors: Vec::new(),
            gpus: FxHashMap::default(),
            prepared: FxHashMap::default(),
            simulation: Simulation::new(physics),
            dressing,
            liquid: Playback::Off,
            liquid_scene: Arc::default(),
            pacer: Pacer::default(),
            captures: VecDeque::new(),
            posed_at: None,
            drawn_at: None,
            size: PixelSize::ZERO,
            dirty: true,
            seen: Seen::default(),
            errors: Vec::new(),
            notify: None,
            outputs: Outputs::default(),
            unloadable: FxHashSet::default(),
            props: Vec::new(),
            prop_gpus: FxHashMap::default(),
            prop_prepared: FxHashMap::default(),
            unloadable_props: FxHashSet::default(),
            hearing: None,
            settling: Settling::default(),
            picks: Vec::new(),
            picker: None,
        }
    }

    pub fn attach_bake(&mut self, bake: Bake) {
        self.liquid = Playback::baked(bake);
    }

    pub fn notify_with(&mut self, notify: ProgressCallback) {
        self.dressing.notify_with(Arc::clone(&notify));
        self.notify = Some(notify);
    }

    pub(super) fn replica(&self) -> Render {
        let mut replica = Render::new(self.simulation.is_enabled(), self.dressing.replica());
        replica.simulation = self.simulation.replicate();
        replica.liquid = Playback::simulated();
        replica
    }

    pub(super) fn fail(&mut self, error: StageError) {
        self.errors.push(error);
        if let Some(notify) = &self.notify {
            notify();
        }
    }

    fn scene_source(&self) -> Arc<dyn SceneSource> {
        Arc::clone(&self.liquid_scene) as Arc<dyn SceneSource>
    }

    pub(super) fn sync(&mut self, input: &mut Input) {
        self.settling.order(input.settles.drain(..));
        self.prepared.extend(input.prepared.drain(..));
        self.prop_prepared.extend(input.prop_prepared.drain(..));
        self.captures
            .extend(input.captures.drain(..).map(PendingCapture::new));
        self.picks.append(&mut input.picks);
        let scene = &input.scene;
        if self.seen.revision == input.revision {
            return;
        }
        self.seen.revision = input.revision;
        self.dirty = true;
        self.sync_props(scene);
        let cast = self.actors.len();
        self.actors
            .retain(|actor| scene.members.iter().any(|member| member.id == actor.id));
        let gone: Vec<FigureId> = self
            .gpus
            .keys()
            .copied()
            .filter(|id| !scene.members.iter().any(|member| member.id == *id))
            .collect();
        for id in gone {
            self.gpus.remove(&id);
            self.dressing.forget(id);
            self.simulation.forget(id);
        }
        self.prepared
            .retain(|id, _| scene.members.iter().any(|member| member.id == *id));
        if self.actors.len() != cast {
            self.simulation.recast();
            self.posed_at = None;
        }
        for actor in &mut self.actors {
            let Some(member) = scene.members.iter().find(|member| member.id == actor.id) else {
                continue;
            };
            let replayed = match (&actor.playback, &member.playback) {
                (Some(one), Some(two)) => !Arc::ptr_eq(one, two),
                (one, two) => one.is_some() != two.is_some(),
            };
            if replayed {
                actor.playback = member.playback.clone();
                actor.rested = false;
                self.posed_at = None;
            }
            if actor.hold(scene.pending.as_ref()) {
                self.posed_at = None;
            }
            if actor.physics != member.physics {
                actor.physics = member.physics;
                self.posed_at = None;
            }
        }
        let mut resource = input.resourced;
        if self.seen.physics != Some(scene.physics) {
            self.seen.physics = Some(scene.physics);
            if self.simulation.set_mode(scene.physics) {
                self.posed_at = None;
                resource.get_or_insert(None);
            }
        }
        if self.simulation.set_quality(scene.quality) {
            resource.get_or_insert(None);
        }
        if self.seen.restarts != scene.restarts {
            self.seen.restarts = scene.restarts;
            self.simulation.restart();
            self.posed_at = None;
            resource = Some(Some(0));
        }
        if self.seen.paused != scene.liquid_paused {
            self.seen.paused = scene.liquid_paused;
            self.liquid.pause(scene.liquid_paused);
        }
        if self.seen.recomputes != scene.recomputes {
            self.seen.recomputes = scene.recomputes;
            self.liquid.recompute();
        }
        if !Arc::ptr_eq(&self.seen.wind, &scene.wind) || self.seen.drafts != scene.drafts {
            self.seen.wind = Arc::clone(&scene.wind);
            self.seen.drafts = scene.drafts.clone();
            self.simulation.wake();
        }
        if let Some(since) = resource {
            self.update_liquid_scene(scene, since);
        }
    }

    pub(super) fn update_liquid_scene(&mut self, scene: &Scene, hint: Option<u32>) {
        let mut figures: Vec<CastMember> = scene.members.clone();
        figures.sort_by_key(|member| member.id);
        let built = Arc::new(LiquidScene::new(
            figures,
            Arc::clone(&scene.liquids),
            Arc::clone(&scene.wind),
            self.simulation.cloth_scene(),
        ));
        let since = [hint, built.changed_from(&self.liquid_scene)]
            .into_iter()
            .flatten()
            .min();
        self.liquid_scene = built;
        self.liquid.set_source(&self.scene_source(), since);
    }

    pub(super) fn prepare(&mut self, scene: &Scene) {
        for member in &scene.members {
            if !self.gpus.contains_key(&member.id) && !self.prepared.contains_key(&member.id) {
                let prepared = Prepared::new(Arc::clone(&member.model), &UploadOptions::default());
                self.prepared.insert(member.id, prepared);
            }
        }
        self.prepare_props(scene);
    }

    pub(super) fn upload(&mut self, renderer: &mut Renderer, scene: &Scene) {
        self.upload_props(renderer, scene);
        for member in &scene.members {
            if self.gpus.contains_key(&member.id) || self.unloadable.contains(&member.id) {
                continue;
            }
            let Some(prepared) = self.prepared.remove(&member.id) else {
                continue;
            };
            match GpuModel::upload_prepared(renderer, prepared) {
                Ok(gpu) => {
                    let mut actor = Actor::cast(member.clone(), gpu.instance());
                    actor.hold(scene.pending.as_ref());
                    self.actors.push(actor);
                    self.gpus.insert(member.id, gpu);
                    self.simulation.recast();
                    self.posed_at = None;
                    self.dirty = true;
                }
                Err(error) => {
                    self.unloadable.insert(member.id);
                    self.fail(StageError::Upload(error));
                }
            }
        }
    }

    pub(super) fn draft(&mut self, mut input: Input, ctx: SceneCtx<'_>, now: Instant) -> Draft {
        self.sync(&mut input);
        let size = PixelSize::new(ctx.width, ctx.height);
        let aspect = ctx.aspect();
        let staged = match self.awaits_upload(&input.scene) || !self.captures.is_empty() {
            true => Staged::Deferred,
            false if self.pacer.is_due(now) => self
                .pose(&input, ctx.gpu, size, aspect, now)
                .map_or(Staged::Idle, |posed| Staged::Posed(Box::new(posed))),
            false => Staged::Idle,
        };
        Draft {
            input,
            now,
            size,
            aspect,
            uploads: ctx.uploads.clone(),
            staged,
        }
    }

    pub(super) fn record(
        &mut self,
        draft: Draft,
        renderer: &mut Renderer,
    ) -> (Option<Frame>, Published) {
        let Draft {
            input,
            now,
            size,
            aspect,
            uploads,
            staged,
        } = draft;
        self.upload(renderer, &input.scene);
        let posed = match staged {
            Staged::Deferred => {
                self.render_captures(renderer, &input.scene);
                match self.pacer.is_due(now) {
                    true => self.pose(&input, renderer.gpu(), size, aspect, now),
                    false => None,
                }
            }
            Staged::Posed(posed) => Some(*posed),
            Staged::Idle => None,
        };
        let frame = posed.map(|posed| self.finish(renderer, &input.scene, posed));
        if frame.is_some() {
            self.pacer.drew(now);
        }
        if input.wants_snapshot {
            self.snapshot_cloth();
        }
        self.answer_picks();
        let drew = frame.is_some();
        (frame, self.published(&input, now, drew, uploads))
    }

    fn awaits_upload(&self, scene: &Scene) -> bool {
        let figures = scene.members.iter().any(|member| {
            !self.gpus.contains_key(&member.id)
                && !self.unloadable.contains(&member.id)
                && self.prepared.contains_key(&member.id)
        });
        let props = scene.props.iter().any(|member| {
            let id = member.id();
            !self.prop_gpus.contains_key(&id)
                && !self.unloadable_props.contains(&id)
                && self.prop_prepared.contains_key(&id)
        });
        figures || props
    }

    fn published(
        &mut self,
        input: &Input,
        now: Instant,
        drew: bool,
        uploads: Uploads,
    ) -> Published {
        if let Some(error) = self.liquid.take_error() {
            self.errors.push(StageError::Liquid(error));
        }
        let graspable = self.simulation.is_clothed() && !self.cloth_from_liquid();
        let built = !self.dirty;
        let prop_bounds = self.prop_bounds();
        let outputs = &mut self.outputs;
        if built {
            outputs.revision = input.revision;
        }
        outputs.restless =
            self.simulation.is_restless() || !self.captures.is_empty() || self.settling.is_busy();
        outputs.settling = self.settling.settling().into();
        outputs.posed_at = self.posed_at;
        outputs.size = self.size;
        outputs.due = Some(self.pacer.due(now));
        outputs.progress = self.liquid.progress().map(Arc::new);
        outputs.graspable = graspable;
        outputs.bounds = Arc::new(
            self.actors
                .iter()
                .filter(|actor| actor.visible)
                .map(|actor| (actor.id, actor.instance.bounds()))
                .collect(),
        );
        outputs.prop_bounds = prop_bounds.into();
        Published {
            outputs: outputs.clone(),
            errors: std::mem::take(&mut self.errors),
            drew,
            uploads,
            settled: self.settling.take_settled(),
        }
    }

    fn pose(
        &mut self,
        input: &Input,
        gpu: &Gpu,
        size: PixelSize,
        aspect: f32,
        now: Instant,
    ) -> Option<Posed> {
        let scene = &input.scene;
        if self.size != size {
            self.size = size;
            self.dirty = true;
        }
        let (time, running) = (input.time, input.running);
        self.liquid.set_target_step(step_of(input.length.max(time)));
        if self.liquid.is_stale(step_of(time)) {
            self.dirty = true;
        }
        self.request_cloth_assets(scene);
        let moved = self.posed_at != Some(time);
        if moved {
            self.simulation.wake();
        }
        let estimated = self.actors.iter().any(Actor::is_estimated);
        if moved || estimated || self.simulation.is_restless() {
            self.step_physics(gpu, scene, time, running, now);
            self.posed_at = Some(time);
            self.dirty = true;
        }
        let settling = !self.settling.is_idle();
        if settling {
            self.place_props(scene, time);
            self.settle_garments(gpu, scene, time);
        }
        let roused = self.dressing.take_roused();
        if !std::mem::take(&mut self.dirty) && !roused {
            return None;
        }

        let shot = scene.shot(time, running);
        let mount = self.mount(scene.follow_at(time, running));
        self.outputs.mount = mount;
        if !settling {
            self.place_props(scene, time);
        }
        let through = self.through_camera(scene, time);
        let camera = match through {
            Some((_, view)) => view.camera(aspect),
            None => shot.camera(aspect, mount),
        };
        let mut projection = scene
            .focus
            .and_then(|focus| self.actors.iter().find(|actor| actor.id == focus))
            .map(|actor| actor.projection(camera.view_projection()));
        if let Some(projection) = &mut projection {
            self.project_grips(projection, time);
        }
        self.outputs.projection = projection.map(Arc::new);
        self.outputs.aiming = self
            .aim_emitter(scene, camera.view_projection(), time, running)
            .map(Arc::new);
        self.outputs.vane =
            self.project_wind(scene, camera.view_projection(), shot.focus(mount), time);
        self.outputs.paint_surface =
            self.paint_surface_at(scene, camera.view_projection(), camera.position());
        let poured = self.pour(gpu, time);
        Some(Posed {
            camera,
            framing: Framing::Picture,
            time,
            playing: running,
            size,
            through: through.map(|(id, _)| id),
            poured,
        })
    }

    fn finish(&mut self, renderer: &mut Renderer, scene: &Scene, posed: Posed) -> Frame {
        let mut frame = self.dress(renderer, scene, &posed);
        let Posed {
            camera,
            time,
            through,
            ..
        } = posed;
        let view_projection = camera.view_projection();
        self.outputs.prop_frame = self.project_prop(scene, view_projection);
        self.outputs.camera_marks = self.mark_cameras(view_projection, through);
        self.outputs.view_projection = Some(view_projection);
        self.hear(scene, camera.view, time);
        self.outputs.speaker_frames = self.project_speakers(scene, view_projection, time).into();
        let marks = self.dressing.marks();
        self.outputs.emitters = (!marks.is_empty()).then(|| {
            Arc::new(EmitterMarks {
                view_projection,
                marks: marks.to_vec(),
            })
        });
        let lit = self.dressing.lit();
        self.outputs.lights = Some(Arc::new(LightMarks {
            view_projection,
            eye: lit.eye,
            focus: lit.focus,
            marks: lit.marks.clone(),
        }));
        if self
            .drawn_at
            .is_some_and(|before| time < before || time - before > LONGEST_STEP)
        {
            frame.cut();
        }
        self.drawn_at = Some(time);
        frame
    }

    pub(super) fn mount(&self, follow: Option<&Anchor>) -> Option<Mat4> {
        let follow = follow?;
        self.actors
            .iter()
            .find(|actor| actor.name == follow.figure)?
            .bone_frame(&follow.bone)
    }

    pub(super) fn pose_at(&mut self, gpu: &Gpu, scene: &Scene, time: f32) -> f32 {
        self.request_cloth_assets(scene);
        let mut shown = time;
        for lead_time in self.simulation.lead_in(time, &self.actors) {
            shown = self.step_physics(gpu, scene, lead_time, true, Instant::now());
        }
        self.posed_at = None;
        shown
    }

    pub(crate) fn request_cloth_assets(&mut self, scene: &Scene) {
        let mut cloth_assets_dropped = false;
        for at in 0..self.actors.len() {
            let id = self.actors[at].id;
            if !scene.has_enabled_cloth(id) {
                if self.simulation.has_cloth_asset(id) {
                    self.simulation.forget(id);
                    cloth_assets_dropped = true;
                }
                continue;
            }
            let Some(figure_cloth) = scene.figure_cloth.get(&id) else {
                continue;
            };
            let Some(member) = scene.members.iter().find(|member| member.id == id) else {
                continue;
            };
            let absent = self.actors[at].absent();
            if let Err(error) = self.simulation.want(Wanted {
                figure: id,
                model: &member.model,
                anatomy: &member.anatomy,
                cloth_settings: &figure_cloth.cloth_settings,
                analysis: figure_cloth.current_analysis(),
                revision: figure_cloth.revision,
                absent: &absent,
            }) {
                self.fail(StageError::Physics(error));
            }
        }
        if cloth_assets_dropped {
            self.update_liquid_scene(scene, None);
        }
    }

    fn step_physics(
        &mut self,
        gpu: &Gpu,
        scene: &Scene,
        time: f32,
        running: bool,
        now: Instant,
    ) -> f32 {
        let input = StepInput {
            time,
            running,
            now,
            stepping: !self.cloth_from_liquid(),
            wind: scene.wind_at(time),
        };
        let output = self.simulation.step(&mut self.actors, gpu.compute(), input);
        if let Some(error) = output.error {
            self.fail(StageError::Physics(error));
        }
        if output.cloth_changed {
            self.update_liquid_scene(scene, None);
        }
        output.shown
    }

    pub(super) fn cloth_from_liquid(&self) -> bool {
        matches!(self.liquid, Playback::Simulated(_))
            && !SceneSource::emitters(self.liquid_scene.as_ref()).is_empty()
    }

    pub(super) fn aim_liquid(&self, time: f32) {
        let step = step_of(time);
        let target = self
            .liquid
            .progress()
            .map_or(step, |progress| progress.target_step.max(step));
        self.liquid.set_target_step(target);
    }

    pub(super) fn awaits_liquid(&self, time: f32) -> bool {
        !SceneSource::emitters(self.liquid_scene.as_ref()).is_empty()
            && self
                .liquid
                .progress()
                .is_some_and(|progress| progress.awaits(step_of(time)))
    }

    fn pour(&mut self, gpu: &Gpu, time: f32) -> Option<SceneFrame> {
        let compute = gpu.compute().ok()?;
        let scene_source = self.scene_source();
        match self.liquid.frame(&compute, &scene_source, step_of(time)) {
            Ok(scene_frame) => scene_frame,
            Err(error) => {
                self.fail(StageError::Liquid(error));
                None
            }
        }
    }

    pub(super) fn compose_still(
        &mut self,
        renderer: &mut Renderer,
        scene: &Scene,
        viewpoint: Viewpoint,
        time: f32,
        size: PixelSize,
    ) -> Frame {
        let poured = self.pour(renderer.gpu(), time);
        let posed = Posed {
            camera: viewpoint.camera,
            framing: viewpoint.framing,
            time,
            playing: false,
            size,
            through: None,
            poured,
        };
        self.dress(renderer, scene, &posed)
    }

    fn dress(&mut self, renderer: &mut Renderer, scene: &Scene, posed: &Posed) -> Frame {
        let &Posed {
            camera,
            framing,
            time,
            playing,
            size,
            ..
        } = posed;
        let scene_frame = &posed.poured;
        let mut frame = Frame::new(camera);
        frame.time(time).outline(Outline {
            enabled: false,
            ..Outline::default()
        });
        let eye = match framing {
            Framing::Picture => camera.position(),
            Framing::Panorama { centre } => {
                frame.cut().surround(centre);
                centre
            }
        };
        let cameras = self.camera_items();
        let dressed_props = dressed_props(&self.props);
        let wets = matches!(scene.liquids.settings.wetness, Wetness::On { .. });
        let players: Vec<Player<'_>> = self
            .actors
            .iter()
            .enumerate()
            .filter_map(|(at, actor)| {
                if !actor.visible || !self.gpus.contains_key(&actor.id) {
                    return None;
                }
                Some(Player {
                    id: actor.id,
                    name: &actor.name,
                    look_name: actor.look_name,
                    head: actor.head.map(|head| head.place(&actor.instance)),
                    instance: &actor.instance,
                    focused: scene.focus == Some(actor.id),
                    channel: figure_channel(at),
                })
            })
            .collect();
        let everyone_placed = vec![true; self.props.len()];
        let (actors, props) = (&self.actors, &self.props);
        let holders = |holder: &Holder| holder_world(actors, props, holder, &everyone_placed);
        let staged = self.dressing.stage_with(
            renderer,
            &mut frame,
            &scene.look,
            Moment {
                camera: &camera,
                eye,
                unframed: framing != Framing::Picture,
                time,
                playing,
                players: &players,
                holders: &holders,
                light: scene
                    .light_draft
                    .filter(|draft| draft.frame == frame_of(time)),
            },
            &mut self.gpus,
            Dressees {
                props: &dressed_props,
                gpus: &mut self.prop_gpus,
                screens: Some(ScreenScene {
                    cameras: &cameras,
                    size,
                }),
            },
        );
        for (motion_bake, estimated) in self.actors.iter().filter_map(Actor::baking) {
            self.dressing.await_bake(motion_bake, estimated);
        }
        let mut failure = None;
        for player in &players {
            let Some(gpu) = self.gpus.get(&player.id) else {
                continue;
            };
            if let Err(error) = gpu.refresh_materials(renderer, player.instance) {
                failure = Some(StageError::Upload(error));
            }
            let figure = staged.figures.get(&player.id).copied();
            let baked = scene_frame
                .as_ref()
                .filter(|_| self.simulation.is_enabled())
                .map(|scene_frame| scene_frame.drapes(&mut frame, FigureKey(player.id.number())))
                .filter(|drapes| !drapes.is_empty());
            let drapes = baked.unwrap_or_else(|| self.simulation.drapes(&mut frame, player.id));
            let drawing = gpu
                .drawing(player.instance)
                .layers(FIGURE_LAYERS)
                .light_channels(DEFAULT_LIGHT_CHANNELS | player.channel);
            let drawing = match figure {
                Some(figure) => drawing.figure(figure),
                None => drawing,
            };
            let drawing = match scene.highlighted(PickSubject::Figure(player.id)) {
                Some(materials) => drawing.selected(materials),
                None => drawing,
            };
            let hidden = self
                .actors
                .iter()
                .find(|actor| actor.id == player.id)
                .map_or(&[][..], |actor| actor.hidden.as_slice());
            let drawing = drawing.hidden(hidden);
            let drawing = drapes
                .into_iter()
                .fold(drawing, |drawing, (node, drape)| drawing.drape(node, drape));
            let wetness = scene_frame
                .as_ref()
                .filter(|_| wets)
                .and_then(|scene_frame| {
                    scene_frame.wetness(&mut frame, FigureKey(player.id.number()))
                });
            match wetness {
                Some(wetness) => drawing.wet(wetness).draw_into(&mut frame),
                None => drawing.draw_into(&mut frame),
            }
        }
        if let Some(error) = self.draw_props(renderer, &mut frame, scene) {
            failure = Some(error);
        }
        if let Some(reason) = self.dressing.take_failure() {
            failure = Some(StageError::Look(reason));
        }
        if let Some(error) = failure {
            self.fail(error);
        }
        if let Some(scene_frame) = scene_frame {
            scene_frame.draw_fluid(&mut frame, self.liquid_scene.materials());
        }
        self.dressing.show_screens(renderer, &mut frame);
        if let Some(reason) = self.dressing.take_failure() {
            self.fail(StageError::Look(reason));
        }
        frame
    }
}

impl std::fmt::Debug for Render {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Render")
            .field("actors", &self.actors.len())
            .field("gpus", &self.gpus.len())
            .finish_non_exhaustive()
    }
}
