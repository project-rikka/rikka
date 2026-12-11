mod assets;
mod materials;
mod passes;
pub(crate) mod screens;
pub(crate) mod wake;

use std::borrow::Cow;

use std::path::Path;
use std::sync::Arc;

use animator_cast::{FigureId, PropId};
use animator_look::world::{BackdropVideo, rigid};
use animator_look::{Evaluated, GraphRef, Linked, Look, Name, Plans, Resolver, shared_library};
use animator_motion::MotionBake;
use animator_prop::Holder;
use animator_shader::{Listener, SharedCompiler, SharedShaders};
use rikka_gpu::{TextureFormat, TextureId};
use rikka_model::glam::{Mat4, Vec3};
use rikka_model::mmd::FRAMES_PER_SECOND;
use rikka_model::{Instance, MaterialId};
use rikka_model_gpu::GpuModel;
use rikka_renderer::Renderer;
use rikka_renderer_3d::{
    Background, BackgroundPicture, BuiltinEffect, Camera, Composite, EffectId,
    FigureId as DrawnFigure, Frame, Grid, Head, LightProfileId, PanoramaSun, ParameterSpec,
    TextureBinding, TextureKind,
};
use rikka_shader_compile::{Resolve, composite};
use rikka_shader_graph::{PixelStep, SocketRef, SocketValue};
use rikka_video::Pace;
use rustc_hash::FxHashMap;

use crate::floor::Floors;
use crate::marks::{EmitterMark, LightDraft, LightMark};
use crate::videos::Videos;
use assets::Assets;
use materials::{Dressed, Sources};
use passes::Passes;
pub(crate) use screens::ScreenScene;
use screens::{Dressee, Placed, Screens, Surfaced};
use wake::Wake;

pub use assets::is_color_lookup;

const GRID_COLOR: Vec3 = Vec3::new(0.9, 0.92, 0.95);
const GRID_OPACITY: f32 = 0.25;
const GRID_SPACING: f32 = 5.0;
const GRID_REACH: f32 = 50.0;
const NEAREST_FOCUS: f32 = 0.1;

pub(super) struct Player<'a> {
    pub(super) id: FigureId,
    pub(super) name: &'a str,
    pub(super) look_name: Name,
    pub(super) head: Option<Head>,
    pub(super) instance: &'a Instance,
    pub(super) focused: bool,
    pub(super) channel: u32,
}

pub(super) type Holders<'a> = &'a dyn Fn(&Holder) -> Option<Mat4>;

pub(super) struct Moment<'a, 'p> {
    pub(super) camera: &'a Camera,
    pub(super) time: f32,
    pub(super) playing: bool,
    pub(super) players: &'a [Player<'p>],
    pub(super) holders: Holders<'a>,
    pub(super) light: Option<LightDraft>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Lit {
    pub(super) eye: Vec3,
    pub(super) focus: Vec3,
    pub(super) marks: Vec<LightMark>,
}

pub(super) struct Staged {
    pub(super) figures: FxHashMap<FigureId, DrawnFigure>,
}

pub(super) struct DressedProp<'a> {
    pub(super) id: PropId,
    pub(super) look_name: Name,
    pub(super) instance: &'a Instance,
}

pub(super) struct Dressees<'a, 'p> {
    pub(super) props: &'a [DressedProp<'a>],
    pub(super) gpus: &'p mut FxHashMap<PropId, GpuModel>,
    pub(super) screens: Option<ScreenScene<'a>>,
}

pub struct Dressing {
    shaders: SharedShaders,
    passes: Passes,
    assets: Assets,
    floors: Floors,
    plans: Plans,
    videos: Videos,
    screens: Screens,
    dressed: FxHashMap<FigureId, Dressed>,
    dressed_props: FxHashMap<PropId, Dressed>,
    marks: Vec<EmitterMark>,
    lit: Lit,
    wake: Wake,
    listener: Option<Listener>,
    failures: Vec<String>,
    reported: Option<String>,
    reported_video: Option<String>,
}

impl std::fmt::Debug for Dressing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Dressing")
            .field("dressed", &self.dressed.len())
            .field("wake", &self.wake)
            .finish_non_exhaustive()
    }
}

impl Dressing {
    pub fn new(shaders: SharedShaders, compiler: SharedCompiler) -> Self {
        let wake = Wake::default();
        let mut videos = Videos::new(TextureFormat::Rgba8Srgb);
        videos.wake_with(wake.listener());
        let mut screens = Screens::default();
        screens.wake_with(wake.listener());
        Self {
            shaders,
            passes: Passes::new(compiler),
            assets: Assets::default(),
            floors: Floors::default(),
            plans: Plans::default(),
            videos,
            screens,
            dressed: FxHashMap::default(),
            dressed_props: FxHashMap::default(),
            marks: Vec::new(),
            lit: Lit::default(),
            wake,
            listener: None,
            failures: Vec::new(),
            reported: None,
            reported_video: None,
        }
    }

    pub(super) fn replica(&self) -> Self {
        Self::new(self.shaders.clone(), self.passes.compiler().clone())
    }

    pub(super) fn notify_with(&mut self, notify: rikka_physics::ProgressCallback) {
        self.wake.notify_with(notify);
        let listener = self.wake.listener();
        self.shaders.lock().watch(&listener);
        self.videos.wake_with(Arc::clone(&listener));
        self.screens.wake_with(Arc::clone(&listener));
        self.listener = Some(listener);
    }

    pub(super) fn take_roused(&self) -> bool {
        self.wake.take()
    }

    pub(super) fn forget(&mut self, figure: FigureId) {
        self.dressed.remove(&figure);
    }

    pub(super) fn forget_prop(&mut self, prop: PropId) {
        self.dressed_props.remove(&prop);
    }

    pub(super) fn is_settled(&self) -> bool {
        !self.wake.is_waiting()
    }

    pub(super) fn await_bake(&self, motion_bake: &MotionBake, estimated: bool) {
        if estimated {
            self.wake.wait();
        }
        if let Some(listener) = &self.listener {
            motion_bake.watch(listener);
        }
    }

    pub(super) fn marks(&self) -> &[EmitterMark] {
        &self.marks
    }

    pub(super) fn lit(&self) -> &Lit {
        &self.lit
    }

    pub(super) fn show_screens(&mut self, renderer: &mut Renderer, frame: &mut Frame) {
        self.screens.show(renderer, frame, &mut self.failures);
    }

    pub(super) fn take_failure(&mut self) -> Option<String> {
        (!self.failures.is_empty()).then(|| std::mem::take(&mut self.failures).join("; "))
    }

    pub(super) fn stage(
        &mut self,
        renderer: &mut Renderer,
        frame: &mut Frame,
        look: &Look,
        moment: Moment<'_, '_>,
        gpus: &mut FxHashMap<FigureId, GpuModel>,
    ) -> Staged {
        let mut none = FxHashMap::default();
        let dressees = Dressees {
            props: &[],
            gpus: &mut none,
            screens: None,
        };
        self.stage_with(renderer, frame, look, moment, gpus, dressees)
    }

    pub(super) fn stage_with(
        &mut self,
        renderer: &mut Renderer,
        frame: &mut Frame,
        look: &Look,
        moment: Moment<'_, '_>,
        gpus: &mut FxHashMap<FigureId, GpuModel>,
        dressees: Dressees<'_, '_>,
    ) -> Staged {
        let Moment {
            camera,
            time,
            playing,
            players,
            holders,
            light,
        } = moment;
        self.wake.begin_frame();
        self.passes.begin();
        self.videos.begin();
        self.marks.clear();
        self.lit.marks.clear();
        let library = shared_library();
        let mut evaluated = match self
            .plans
            .evaluate(look, library, time * FRAMES_PER_SECOND, time)
        {
            Ok(evaluated) => {
                self.reported = None;
                evaluated
            }
            Err(error) => {
                let reason = error.to_string();
                if self.reported.as_ref() != Some(&reason) {
                    self.failures.push(reason.clone());
                    self.reported = Some(reason);
                }
                self.videos.end();
                return Staged {
                    figures: players
                        .iter()
                        .map(|player| (player.id, frame.figure(Default::default())))
                        .collect(),
                };
            }
        };
        let eye = camera.position();
        let focus = focus_point(players);
        if let Some(focus) = focus {
            evaluated.autofocus(focus.distance(eye).max(NEAREST_FOCUS));
        }
        let world = match light {
            Some(draft) => {
                let mut drafted = evaluated.world.clone();
                match drafted.place_light(&[draft.node], draft.placement) {
                    true => Cow::Owned(drafted),
                    false => Cow::Borrowed(&evaluated.world),
                }
            }
            None => Cow::Borrowed(&evaluated.world),
        };
        let world = world.as_ref();
        let lit_focus = focus.unwrap_or(Vec3::ZERO);
        self.lit.eye = eye;
        self.lit.focus = lit_focus;
        self.lit.marks.extend(world.lights.iter().map(|look| {
            let holder = look.holder.as_ref().and_then(holders).map(rigid);
            LightMark {
                look: look.clone(),
                frame: look.frame_in(look.parent(holders), lit_focus, eye),
                holder,
            }
        }));
        let background = match world.backdrop_video() {
            Some(video) => self.backdrop(renderer, video, time, playing, world.background()),
            None => world.background(),
        };
        let figures: FxHashMap<FigureId, DrawnFigure> = {
            let mut resolving = Resolving {
                renderer: &mut *renderer,
                assets: &mut self.assets,
                passes: &mut self.passes,
                wake: &self.wake,
                failures: &mut self.failures,
                evaluated: &evaluated,
                gpus,
                shaders: &self.shaders,
            };
            let mut built = world.look(&mut resolving);
            self.marks.extend(
                world
                    .emitters
                    .iter()
                    .zip(&built.emitters)
                    .map(|(look, emitter)| EmitterMark {
                        node: look.node.clone(),
                        shape: emitter.shape,
                        transform: emitter.track.transform_at(time),
                    }),
            );
            built.composite =
                match composite(&evaluated.composite, &evaluated.records, &mut resolving) {
                    Ok(composite) => composite,
                    Err(error) => {
                        resolving.failures.push(format!("composite: {error}"));
                        Composite::new()
                    }
                };
            frame
                .look(built)
                .ambient(world.ambient())
                .background(background);
            let linked: Vec<Linked<'_>> = players
                .iter()
                .map(|player| Linked {
                    name: player.name,
                    channel: player.channel,
                })
                .collect();
            for light in world.lights(lit_focus, eye, &linked, holders, &mut resolving) {
                match light {
                    Ok(light) => {
                        frame.light(light);
                    }
                    Err(error) => resolving.failures.push(error.to_string()),
                }
            }
            players
                .iter()
                .map(|player| {
                    let drawn = world.drawn_figure(player.name, player.head, &mut resolving);
                    (player.id, frame.figure(drawn))
                })
                .collect()
        };
        if let Some(floor) = world.floor()
            && let Err(error) = self.floors.draw(renderer, frame, floor)
        {
            self.failures.push(format!("floor: {error}"));
        }
        frame.grid(Grid {
            enabled: world.grid(),
            color: GRID_COLOR,
            opacity: GRID_OPACITY,
            spacing: GRID_SPACING,
            reach: GRID_REACH,
            vertical_axis: false,
        });
        let placed = match &dressees.screens {
            Some(scene) => {
                let surfaces: Vec<Surfaced<'_>> = players
                    .iter()
                    .map(|player| Surfaced {
                        dressee: Dressee::Figure(player.id),
                        name: player.look_name,
                        instance: player.instance,
                    })
                    .chain(dressees.props.iter().map(|prop| Surfaced {
                        dressee: Dressee::Prop(prop.id),
                        name: prop.look_name,
                        instance: prop.instance,
                    }))
                    .collect();
                self.screens.plan(
                    renderer,
                    &evaluated,
                    &surfaces,
                    scene,
                    screens::Moment {
                        camera,
                        time,
                        playing,
                    },
                    screens::Sources {
                        assets: &mut self.assets,
                        wake: &self.wake,
                        failures: &mut self.failures,
                    },
                )
            }
            None => Placed::default(),
        };
        let mut sources = Sources {
            shaders: &self.shaders,
            assets: &mut self.assets,
            wake: &self.wake,
            failures: &mut self.failures,
        };
        for player in players {
            let Some(gpu) = gpus.get_mut(&player.id) else {
                continue;
            };
            let dressed = self.dressed.entry(player.id).or_default();
            let fed = placed.of(Dressee::Figure(player.id));
            dressed.dress(
                renderer,
                gpu,
                player.look_name,
                &evaluated,
                &mut sources,
                fed,
            );
        }
        for prop in dressees.props {
            let Some(gpu) = dressees.gpus.get_mut(&prop.id) else {
                continue;
            };
            let dressed = self.dressed_props.entry(prop.id).or_default();
            let fed = placed.of(Dressee::Prop(prop.id));
            dressed.dress(renderer, gpu, prop.look_name, &evaluated, &mut sources, fed);
        }
        self.passes.sweep(renderer);
        self.videos.end();
        Staged { figures }
    }

    fn backdrop(
        &mut self,
        renderer: &Renderer,
        video: &BackdropVideo,
        time: f32,
        playing: bool,
        plain: Background,
    ) -> Background {
        let path = Path::new(video.file.as_str());
        if let Some(reason) = self.videos.failure(path) {
            let reason = format!("backdrop video: {reason}");
            if self.reported_video.as_ref() != Some(&reason) {
                self.failures.push(reason.clone());
                self.reported_video = Some(reason);
            }
            self.videos.hold(path);
            return plain;
        }
        self.reported_video = None;
        let duration = self.videos.info(path).and_then(|info| info.duration);
        let Some(at) = video.time_at(time, duration) else {
            return plain;
        };
        let pace = match playing {
            true => Pace::Playing,
            false => Pace::Still,
        };
        let state = self.videos.frame(&renderer.uploads(), path, at, pace, None);
        if !state.is_final() {
            self.wake.wait();
        }
        let color = match plain {
            Background::Color(color) => color,
            _ => Vec3::ZERO,
        };
        match state.shown() {
            Some(shown) => Background::Picture(BackgroundPicture {
                texture: shown.texture,
                color,
                fit: video.fit,
            }),
            None => plain,
        }
    }
}

struct Resolving<'a, 'e> {
    renderer: &'a mut Renderer,
    assets: &'a mut Assets,
    passes: &'a mut Passes,
    wake: &'a Wake,
    failures: &'a mut Vec<String>,
    evaluated: &'a Evaluated<'e>,
    gpus: &'a FxHashMap<FigureId, GpuModel>,
    shaders: &'a SharedShaders,
}

impl Resolver for Resolving<'_, '_> {
    fn texture(&mut self, path: &str, kind: TextureKind) -> Option<TextureBinding> {
        self.assets
            .texture(self.renderer, path, kind, self.wake, self.failures)
    }

    fn panorama(&mut self, path: &str) -> Option<TextureId> {
        self.assets
            .panorama(self.renderer, path, self.wake, self.failures)
    }

    fn panorama_sun(&mut self, path: &str, threshold: f32) -> Option<PanoramaSun> {
        self.assets
            .panorama_sun(self.renderer, path, threshold, self.wake, self.failures)
    }

    fn profile(&mut self, path: &str) -> Option<LightProfileId> {
        self.assets
            .profile(self.renderer, path, self.wake, self.failures)
    }

    fn parameter(&mut self, name: &str) -> Option<ParameterSpec> {
        let imported = self.gpus.values().find_map(|gpu| {
            (0..gpu.model().materials.len()).find_map(|index| {
                let base = gpu.base(MaterialId(index as u32))?;
                base.template().schema().parameter(name).cloned()
            })
        });
        imported.or_else(|| {
            let shaders = self.shaders.lock();
            let keys: Vec<String> = shaders.keys().map(str::to_owned).collect();
            keys.iter().find_map(|key| {
                shaders
                    .material(key)?
                    .template()
                    .schema()
                    .parameter(name)
                    .cloned()
            })
        })
    }
}

impl Resolve for Resolving<'_, '_> {
    fn pixel(&mut self, step: &PixelStep) -> Option<EffectId> {
        self.passes
            .pixel(self.renderer, step, self.wake, self.failures)
    }

    fn builtin(&mut self, effect: BuiltinEffect) -> Option<EffectId> {
        self.passes.builtin(self.renderer, effect, self.failures)
    }

    fn socket(&mut self, at: &SocketRef) -> Option<SocketValue> {
        self.evaluated.socket(&GraphRef::Composite, at)
    }

    fn texture(&mut self, path: &str) -> Option<TextureBinding> {
        self.assets.texture(
            self.renderer,
            path,
            TextureKind::Colour,
            self.wake,
            self.failures,
        )
    }
}

fn focus_point(players: &[Player<'_>]) -> Option<Vec3> {
    let player = players
        .iter()
        .find(|player| player.focused)
        .or_else(|| players.first())?;
    Some(player.head.map_or_else(
        || {
            let bounds = player.instance.bounds();
            (bounds.min + bounds.max) * 0.5
        },
        |head| head.center,
    ))
}
