mod geometry;

use std::path::{Path, PathBuf};
use std::time::Duration;

use animator_cast::{FigureId, PropId};
use animator_look::screen::SLOT;
use animator_look::{Evaluated, Name, ScreenUse};
use animator_screen::{
    Footage, Framing, Plane, Slots, Source, Surface, Timing, projected_extent, view_size,
};
use rikka_gpu::{TextureFormat, TextureId};
use rikka_model::glam::{Mat4, Vec2};
use rikka_model::{Instance, MaterialId};
use rikka_renderer::Renderer;
use rikka_renderer_3d::{
    Camera, CameraWindow, Frame, MAX_SCREENS, Screen, TextureKind, Three, UvFrame, Viewport,
    ViewportConfig,
};
use rikka_shader_graph::SocketRef;
use rikka_types::PixelSize;
use rikka_video::Pace;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::dressing::assets::Assets;
use crate::dressing::wake::Wake;
use crate::props::CameraItem;
use crate::videos::{VideoWake, Videos};
use geometry::surface_of;

const VIDEO_FIT: PixelSize = PixelSize {
    width: 1920,
    height: 1920,
};
const MIRROR_CLEARANCE: f32 = 0.002;
const WINDOW_MARGIN: f32 = 1.01;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum Dressee {
    Figure(FigureId),
    Prop(PropId),
}

pub(crate) struct Surfaced<'a> {
    pub(crate) dressee: Dressee,
    pub(crate) name: Name,
    pub(crate) instance: &'a Instance,
}

pub(crate) struct ScreenScene<'a> {
    pub(crate) cameras: &'a [CameraItem],
    pub(crate) size: PixelSize,
}

pub(crate) struct Moment<'a> {
    pub(crate) camera: &'a Camera,
    pub(crate) time: f32,
    pub(crate) playing: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Fed {
    pub(crate) material: u32,
    pub(crate) socket: SocketRef,
    pub(crate) slot: u32,
}

#[derive(Debug, Default)]
pub(crate) struct Placed {
    fed: FxHashMap<Dressee, Vec<Fed>>,
}

impl Placed {
    pub(crate) fn of(&self, dressee: Dressee) -> &[Fed] {
        self.fed.get(&dressee).map_or(&[], Vec::as_slice)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum ViewKey {
    Camera(String),
    Mirror(Dressee, u32),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Origin {
    View(ViewKey),
    Video(PathBuf, usize),
    Image(PathBuf),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Feed {
    origin: Origin,
    framing: [i32; 4],
}

#[derive(Clone, Copy, Debug)]
enum Shown {
    View(Framing),
    Mirror(Mat4),
    Texture(TextureId, Framing),
}

struct Planned {
    key: ViewKey,
    camera: Camera,
    size: (u32, u32),
}

#[derive(Default)]
struct Plan {
    views: Vec<Planned>,
    shown: Vec<(u32, Origin, Shown)>,
}

struct Want<'a> {
    dressee: Dressee,
    material: u32,
    socket: SocketRef,
    display: &'a ScreenUse,
    surface: Surface,
}

struct Wanted {
    extent: Vec2,
    aspect: f32,
}

pub(crate) struct Screens {
    slots: Slots<Feed>,
    views: FxHashMap<ViewKey, Viewport>,
    lanes: Vec<Videos>,
    wake: Option<VideoWake>,
    plan: Plan,
    reported: FxHashSet<String>,
    noticed: FxHashSet<String>,
}

impl Default for Screens {
    fn default() -> Self {
        Self {
            slots: Slots::new(MAX_SCREENS),
            views: FxHashMap::default(),
            lanes: Vec::new(),
            wake: None,
            plan: Plan::default(),
            reported: FxHashSet::default(),
            noticed: FxHashSet::default(),
        }
    }
}

impl std::fmt::Debug for Screens {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Screens")
            .field("views", &self.views.len())
            .field("lanes", &self.lanes.len())
            .finish_non_exhaustive()
    }
}

pub(super) struct Sources<'a> {
    pub(super) assets: &'a mut Assets,
    pub(super) wake: &'a Wake,
    pub(super) failures: &'a mut Vec<String>,
}

impl Screens {
    pub(crate) fn wake_with(&mut self, wake: VideoWake) {
        for lane in &mut self.lanes {
            lane.wake_with(VideoWake::clone(&wake));
        }
        self.wake = Some(wake);
    }

    pub(super) fn plan(
        &mut self,
        renderer: &Renderer,
        evaluated: &Evaluated<'_>,
        surfaces: &[Surfaced<'_>],
        scene: &ScreenScene<'_>,
        moment: Moment<'_>,
        sources: Sources<'_>,
    ) -> Placed {
        let Sources {
            assets,
            wake,
            failures,
        } = sources;
        self.noticed.clear();
        let mut uses: FxHashMap<String, Vec<ScreenUse>> = FxHashMap::default();
        let mut found: Vec<(Dressee, u32, Option<Surface>, String)> = Vec::new();
        for surfaced in surfaces {
            let count = surfaced.instance.model().materials.len() as u32;
            for (index, slot) in evaluated.look().slots.figure(surfaced.name) {
                let Some(key) = slot.material.as_ref().filter(|_| index < count) else {
                    continue;
                };
                let screens = uses
                    .entry(key.clone())
                    .or_insert_with(|| evaluated.screens(key));
                if screens.is_empty() {
                    continue;
                }
                let surface = surface_of(surfaced.instance, MaterialId(index));
                found.push((surfaced.dressee, index, surface, key.clone()));
            }
        }
        let mut placed = Placed::default();
        let mut wants = Vec::new();
        for (dressee, material, surface, key) in &found {
            for display in &uses[key] {
                let socket = display.node.socket(SLOT);
                match surface {
                    Some(surface) => wants.push(Want {
                        dressee: *dressee,
                        material: *material,
                        socket,
                        display,
                        surface: *surface,
                    }),
                    None => placed.fed.entry(*dressee).or_default().push(Fed {
                        material: *material,
                        socket,
                        slot: self.slots.blank(),
                    }),
                }
            }
        }
        let feeds = self.resolve(
            renderer,
            &wants,
            scene,
            &moment,
            Sources {
                assets,
                wake,
                failures: &mut *failures,
            },
        );
        let keys: Vec<Feed> = feeds
            .iter()
            .flatten()
            .map(|(feed, _)| feed.clone())
            .collect();
        let assigned = self.slots.assign(&keys);
        let mut slots = assigned.into_iter();
        self.plan.shown.clear();
        for (want, feed) in wants.iter().zip(&feeds) {
            let slot = match feed {
                Some((feed, shown)) => match slots.next().flatten() {
                    Some(slot) => {
                        if !self.plan.shown.iter().any(|(held, ..)| *held == slot) {
                            self.plan.shown.push((slot, feed.origin.clone(), *shown));
                        }
                        slot
                    }
                    None => {
                        self.notice("more than 64 screens are shown; the rest stay dark".into());
                        self.slots.blank()
                    }
                },
                None => self.slots.blank(),
            };
            placed.fed.entry(want.dressee).or_default().push(Fed {
                material: want.material,
                socket: want.socket.clone(),
                slot,
            });
        }
        self.report(failures);
        placed
    }

    fn notice(&mut self, reason: String) {
        self.noticed.insert(reason);
    }

    fn report(&mut self, failures: &mut Vec<String>) {
        let noticed = &self.noticed;
        self.reported.retain(|reason| noticed.contains(reason));
        for reason in &self.noticed {
            if self.reported.insert(reason.clone()) {
                failures.push(reason.clone());
            }
        }
    }

    fn resolve(
        &mut self,
        renderer: &Renderer,
        wants: &[Want<'_>],
        scene: &ScreenScene<'_>,
        moment: &Moment<'_>,
        sources: Sources<'_>,
    ) -> Vec<Option<(Feed, Shown)>> {
        let Sources {
            assets,
            wake,
            failures,
        } = sources;
        let view = Vec2::new(scene.size.width as f32, scene.size.height as f32);
        let limit = scene.size.width.max(scene.size.height);
        let view_projection = moment.camera.view_projection();
        let extent_of =
            |surface: &Surface| projected_extent(view_projection, surface.low, surface.high, view);
        let mut cameras: FxHashMap<&str, Wanted> = FxHashMap::default();
        for want in wants {
            if let Source::Camera(name) = &want.display.display.source {
                let extent = extent_of(&want.surface);
                let held = cameras.entry(name.as_str()).or_insert(Wanted {
                    extent,
                    aspect: want.surface.aspect,
                });
                if extent.x * extent.y > held.extent.x * held.extent.y {
                    *held = Wanted {
                        extent,
                        aspect: want.surface.aspect,
                    };
                }
            }
        }
        let mut views = Vec::new();
        for (name, wanted) in &cameras {
            let Some(item) = scene.cameras.iter().find(|item| item.name == *name) else {
                if !name.is_empty() {
                    self.notice(format!("screen: there is no camera named {name}"));
                }
                continue;
            };
            views.push(Planned {
                key: ViewKey::Camera((*name).to_owned()),
                camera: item.view.camera(wanted.aspect),
                size: view_size(wanted.extent, wanted.aspect, limit),
            });
        }
        for lane in &mut self.lanes {
            lane.begin();
        }
        let mut timings: FxHashMap<&Path, Vec<Timing>> = FxHashMap::default();
        let mut feeds = Vec::with_capacity(wants.len());
        let eye = moment.camera.position();
        for want in wants {
            let fit = want.display.display.fit;
            let feed = match &want.display.display.source {
                Source::Off => None,
                Source::Camera(name) => views
                    .iter()
                    .find(|planned| matches!(&planned.key, ViewKey::Camera(held) if held == name))
                    .map(|planned| {
                        let (width, height) = planned.size;
                        let aspect = width as f32 / height.max(1) as f32;
                        let framing = Framing::new(fit, aspect, want.surface.aspect);
                        (
                            Feed {
                                origin: Origin::View(planned.key.clone()),
                                framing: framing.key(),
                            },
                            Shown::View(framing),
                        )
                    }),
                Source::Mirror => match want.surface.mirror() {
                    Some(plane) => {
                        let key = ViewKey::Mirror(want.dressee, want.material);
                        mirror_view(plane, eye).map(|camera| {
                            if !views.iter().any(|planned| planned.key == key) {
                                views.push(Planned {
                                    key: key.clone(),
                                    camera,
                                    size: view_size(
                                        extent_of(&want.surface),
                                        plane.window.aspect(),
                                        limit,
                                    ),
                                });
                            }
                            (
                                Feed {
                                    origin: Origin::View(key),
                                    framing: Framing::WHOLE.key(),
                                },
                                Shown::Mirror(camera.view_projection()),
                            )
                        })
                    }
                    None => {
                        self.notice(format!(
                            "screen: material {} is not flat enough to mirror",
                            want.material + 1
                        ));
                        None
                    }
                },
                Source::Video(footage) => {
                    let lane = {
                        let held = timings.entry(footage.path.as_path()).or_default();
                        match held.iter().position(|timing| *timing == footage.timing) {
                            Some(lane) => lane,
                            None => {
                                held.push(footage.timing);
                                held.len() - 1
                            }
                        }
                    };
                    self.video(renderer, footage, lane, moment, wake)
                        .map(|(texture, aspect)| {
                            let framing = Framing::new(fit, aspect, want.surface.aspect);
                            (
                                Feed {
                                    origin: Origin::Video(footage.path.clone(), lane),
                                    framing: framing.key(),
                                },
                                Shown::Texture(texture, framing),
                            )
                        })
                }
                Source::Image(path) => {
                    let asset = path.to_string_lossy();
                    assets
                        .texture(renderer, &asset, TextureKind::Colour, wake, failures)
                        .map(|binding| {
                            let aspect = renderer
                                .uploads()
                                .extent(binding.texture)
                                .map_or(1.0, |[width, height]| width as f32 / height.max(1) as f32);
                            let framing = Framing::new(fit, aspect, want.surface.aspect);
                            (
                                Feed {
                                    origin: Origin::Image(path.clone()),
                                    framing: framing.key(),
                                },
                                Shown::Texture(binding.texture, framing),
                            )
                        })
                }
            };
            feeds.push(feed);
        }
        for lane in &mut self.lanes {
            lane.end();
        }
        views.sort_by(|one, two| one.key.cmp(&two.key));
        self.plan.views = views;
        feeds
    }

    fn video(
        &mut self,
        renderer: &Renderer,
        footage: &Footage,
        lane: usize,
        moment: &Moment<'_>,
        wake: &Wake,
    ) -> Option<(TextureId, f32)> {
        let (path, timing) = (footage.path.as_path(), footage.timing);
        let pace = match moment.playing {
            true => Pace::Playing,
            false => Pace::Still,
        };
        while self.lanes.len() <= lane {
            let mut videos = Videos::new(TextureFormat::Rgba8Srgb);
            if let Some(wake) = &self.wake {
                videos.wake_with(VideoWake::clone(wake));
            }
            self.lanes.push(videos);
        }
        let videos = &mut self.lanes[lane];
        if let Some(reason) = videos.failure(path) {
            videos.hold(path);
            self.notice(format!("screen video {}: {reason}", path.display()));
            return None;
        }
        let duration = videos
            .info(path)
            .and_then(|info| info.duration)
            .map(|duration| duration.as_secs_f32());
        let Some(local) = timing.local(moment.time, duration) else {
            videos.hold(path);
            return None;
        };
        let state = videos.frame(
            &renderer.uploads(),
            path,
            Duration::from_secs_f32(local.max(0.0)),
            pace,
            Some(VIDEO_FIT),
        );
        if !state.is_final() {
            wake.wait();
        }
        state.shown().map(|shown| {
            let aspect = shown.size.width as f32 / shown.size.height.max(1) as f32;
            (shown.texture, aspect)
        })
    }

    pub(crate) fn show(
        &mut self,
        renderer: &mut Renderer,
        frame: &mut Frame,
        failures: &mut Vec<String>,
    ) {
        let plan = std::mem::take(&mut self.plan);
        self.views
            .retain(|key, _| plan.views.iter().any(|planned| planned.key == *key));
        for planned in &plan.views {
            let (width, height) = planned.size;
            let fits = self
                .views
                .get(&planned.key)
                .is_some_and(|viewport| viewport.width() == width && viewport.height() == height);
            if fits {
                continue;
            }
            match renderer
                .three()
                .create_viewport(ViewportConfig::new(width, height).identity(false))
            {
                Ok(viewport) => {
                    self.views.insert(planned.key.clone(), viewport);
                }
                Err(error) => failures.push(format!("screen view: {error}")),
            }
        }
        let screens: Vec<(u32, Screen)> = plan
            .shown
            .iter()
            .map(|(slot, origin, shown)| {
                let texture = match origin {
                    Origin::View(key) => self.views.get(key).map(Viewport::texture),
                    Origin::Video(..) | Origin::Image(_) => None,
                };
                let screen = match (*shown, texture) {
                    (Shown::View(framing), Some(texture)) => {
                        Screen::framed(texture, uv_frame(framing))
                    }
                    (Shown::Mirror(view_projection), Some(texture)) => {
                        Screen::projected(texture, view_projection)
                    }
                    (Shown::Texture(texture, framing), _) => {
                        Screen::framed(texture, uv_frame(framing))
                    }
                    (Shown::View(_) | Shown::Mirror(_), None) => Screen::BLANK,
                };
                (*slot, screen)
            })
            .collect();
        for planned in &plan.views {
            let Some(viewport) = self.views.get_mut(&planned.key) else {
                continue;
            };
            let mut seen = frame.clone();
            seen.camera(planned.camera);
            for (slot, screen) in &screens {
                seen.screen(*slot, *screen);
            }
            if let Err(error) = renderer.three().render(viewport, &seen) {
                failures.push(format!("screen view: {error}"));
            }
        }
        for (slot, screen) in screens {
            frame.screen(slot, screen);
        }
    }
}

fn uv_frame(framing: Framing) -> UvFrame {
    UvFrame {
        scale: framing.scale,
        offset: framing.offset,
    }
}

fn mirror_view(plane: &Plane, eye: rikka_model::glam::Vec3) -> Option<Camera> {
    let virtual_eye = plane.reflect(eye);
    let toward_eye = plane.normal * plane.normal.dot(eye - plane.center).signum();
    let window = plane.window;
    let clearance = plane.depth + MIRROR_CLEARANCE;
    Camera::through_window(
        virtual_eye,
        &CameraWindow::new(
            window.center + toward_eye * clearance,
            window.half_right * WINDOW_MARGIN,
            window.half_up * WINDOW_MARGIN,
        ),
    )
}
