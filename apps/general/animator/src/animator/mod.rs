mod baking;
mod booth;
mod clipboard;
mod cloth;
mod curves;
mod cuts;
mod edit;
mod editing;
mod exporting;
mod filing;
mod focusing;
mod garments;
mod holding;
mod importing;
mod library;
mod liquids;
mod look;
mod mmd;
mod modes;
mod morphing;
mod motion_export;
mod parenting;
mod picking;
mod placing;
mod posing;
mod pouring;
mod props;
mod recovery;
mod reference;
mod refining;
mod relinking;
mod scene;
mod screens;
mod serving;
mod settings;
mod shaping;
mod sound;
mod sound_editing;
mod subject_motion;
mod subjects;
mod timing;
mod wardrobe;
mod wind;
mod workshop;

use animator_inspector::EmitterNaming;
use animator_library_browser::Shelving;
use animator_shader_editor::{ShaderEditor, Workshop};
use curves::Curves;
use edit::{Edit, Pair};
use filing::Filing;
pub(crate) use importing::{Choosing, MemberChoice};
use library::Shelves;
use subject_motion::SubjectMotion;

pub(crate) use clipboard::Picking;
pub(crate) use filing::is_scene;
pub(crate) use garments::read_garment;
pub(crate) use look::{LookPart, Starter};
pub(crate) use mmd::{
    Affine, Column, Correction, Kind, MmdDialog, Numeric, Reach, Scaling, console,
};
pub(crate) use motion_export::{Exported, MotionExporting, Offer, Target};
pub(crate) use recovery::Stale;
pub(crate) use reference::OPACITY_STEP as REFERENCE_OPACITY_STEP;
pub(crate) use relinking::{Busy as RelinkBusy, Relinking};
pub(crate) use serving::Answer;
pub(crate) use sound_editing::sound_editing;

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use animator_body::Body;
use animator_cast::{Cast, Eye, FigureId, PropId, PropRole, Subject, TakePlayback, time_of};
use animator_document::{Motion, Scene};
use animator_edit::{Channel, History, Position};
use animator_export::Job;
use animator_fluid::{EmitterId, FluidSettings};
use animator_inspector::{Controls, Studio, StudioCore};
use animator_look::world::Sampling;
use animator_look::{Plans, shared_library};
use animator_motion::{Incoming, Mode, Take};
use animator_preferences::{Layout, Preferences};
use animator_shader::{SharedCompiler, SharedShaders, Workbench};
use animator_sound::SoundEdit;
use animator_sound_editor::SoundBoard;
use animator_stage::{Dressing, Render, SharedRender, SharedStage, Stage};
use animator_timeline::Timeline;
use animator_transport::{PlaybackState, Transport};
use rikka_app::prelude::*;
use rikka_assist::{Documents, ToolRegistration};
use rikka_dialog::{Chooser, ChooserResponse, Filter};
use rikka_model::registry;
use rikka_renderer_3d::ViewportConfig;
use rikka_sync::Mutex;
use rikka_ui::{DragOffer, StateAccess};
use rikka_viewport::Viewport3d;
use rustc_hash::FxHashSet;

use crate::arrival::{
    self, Arrival, Arriving, FigureTarget, LoadRequest, LoadTarget, Placement, PropTarget,
};
use crate::output::Output;
use crate::{assistant, wording};

pub(super) const TICKING: &str = "animator.ticking";
const TICK: Duration = Duration::from_millis(30);
const RESTING_SPLIT: f32 = 0.62;
const RESTING_DOCK: f32 = 0.5;
const ZOOM_STEP: f64 = 1.5;
const SOUNDS: [&str; 9] = [
    "audio/mpeg",
    "audio/wav",
    "audio/x-wav",
    "audio/vnd.wave",
    "audio/flac",
    "audio/ogg",
    "audio/x-vorbis+ogg",
    "audio/mp4",
    "audio/aac",
];
const FIGURES: [&str; 2] = ["model/x.pmx", "model/vrm"];
pub(super) const VIDEO_MIME: &str = "video/*";
pub(super) const IMAGE_MIME: &str = "image/*";
const SCREEN_MEDIA: [&str; 2] = [VIDEO_MIME, IMAGE_MIME];
const MOTIONS: [&str; 3] = ["model/x.vmd", "model/x.vrma", "model/x.bvh"];
const SCENES: [&str; 3] = ["model/x.fbx", "model/gltf-binary", "model/gltf+json"];

#[derive(Debug, Default)]
struct Loading {
    asked: Option<Box<serving::Importing>>,
    queue: VecDeque<Batch>,
    choices: VecDeque<Choosing>,
    members: VecDeque<MemberChoice>,
    busy: bool,
    opening: Vec<PathBuf>,
}

#[derive(Debug)]
struct Batch {
    arriving: Arriving,
    placement: Placement,
    asked: Option<Box<serving::Importing>>,
}

fn model_filter() -> Filter {
    with_packages(FIGURES.into_iter().chain(SCENES).fold(
        Filter::named(tr!("animator.add.figure_files").to_string()),
        Filter::mime_type,
    ))
}

fn with_packages(filter: Filter) -> Filter {
    registry()
        .container_extensions()
        .into_iter()
        .fold(filter, |filter, extension| {
            filter.pattern(format!("*.{extension}"))
        })
}

#[derive(Debug, Default)]
struct Morphing {
    query: TextDocument,
    sides: FxHashSet<String>,
    typing: Option<Vec<String>>,
    entry: TextDocument,
}

#[derive(Debug)]
struct Pouring {
    settings: FluidSettings,
    computing: bool,
    naming: TextDocument,
    named: Option<(EmitterId, String)>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum DockTab {
    #[default]
    Timeline,
    Nodes,
    Sound,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum DockLayout {
    Tab(DockTab),
    TimelineBesideNodes,
    TimelineOverSound,
}

#[derive(Debug)]
pub(crate) struct Dock {
    pub(crate) tab: DockTab,
    pub(crate) split: bool,
    pub(crate) ratio: Ratio,
    pub(crate) stack: Ratio,
}

impl Dock {
    pub(crate) fn layout(&self) -> DockLayout {
        match (self.split, self.tab) {
            (false, tab) => DockLayout::Tab(tab),
            (true, DockTab::Sound) => DockLayout::TimelineOverSound,
            (true, DockTab::Timeline | DockTab::Nodes) => DockLayout::TimelineBesideNodes,
        }
    }

    pub(crate) fn shows_nodes(&self) -> bool {
        matches!(
            self.layout(),
            DockLayout::Tab(DockTab::Nodes) | DockLayout::TimelineBesideNodes
        )
    }

    pub(crate) fn shows_sound(&self) -> bool {
        matches!(
            self.layout(),
            DockLayout::Tab(DockTab::Sound) | DockLayout::TimelineOverSound
        )
    }

    pub(crate) fn shows_time_axis(&self) -> bool {
        self.layout() != DockLayout::Tab(DockTab::Nodes)
    }
}

#[derive(Debug, State)]
pub(crate) struct Animator {
    cast: Cast,
    subject: Option<Subject>,
    transport: Transport,
    timeline: Timeline,
    stage: SharedStage,
    render: SharedRender,
    viewport: Viewport3d,
    split: Ratio,
    loading: Loading,
    notice: Option<Label>,
    folder: Option<PathBuf>,
    physics: bool,
    history: History<Subject, Edit>,
    undo_group: Option<u64>,
    clipboard: Option<clipboard::Clipboard>,
    held_at: Option<Position>,
    curves: Curves,
    channel: Channel,
    inspecting: bool,
    output: Output,
    mode: Mode,
    modes: modes::Modes,
    controls: Controls,
    sender: Sender<Animator>,
    seat: Option<ToolRegistration>,
    undo_groups: u64,
    job: Option<Job>,
    exporter: Option<serving::Answer>,
    seen: Option<serving::Seen>,
    pouring: Pouring,
    item_naming: props::ItemNaming,
    preferences: Preferences,
    morphing: Morphing,
    workbench: Workbench,
    shaders: SharedShaders,
    compiler: SharedCompiler,
    look_plans: Plans,
    backdrop_video: Option<animator_look::world::BackdropVideo>,
    sampling: Sampling,
    shader: ShaderEditor,
    dock: Dock,
    sound_board: SoundBoard,
    preparing: FxHashSet<PropId>,
    garments: garments::Garments,
    surface_pick: Option<picking::SurfacePick>,
    shelves: Shelves,
    filing: Filing,
    motion_export: Option<MotionExporting>,
    layout: Layout,
    mmd: mmd::Mmd,
    reference: reference::Referencing,
    refinery: refining::Refinery,
}

impl Animator {
    pub(crate) fn new(
        opening: Vec<PathBuf>,
        preferences: Preferences,
        sender: Sender<Animator>,
    ) -> Self {
        let transport = Transport::default();
        let physics = true;
        let shaders = SharedShaders::default();
        let compiler = SharedCompiler::default();
        let stage: SharedStage = Arc::new(Mutex::new(Stage::new(
            transport.clock(),
            physics,
            preferences.cloth_quality(),
        )));
        let mut built = Render::new(
            physics,
            Dressing::new(Arc::clone(&shaders), compiler.clone()),
        );
        let notify = baking::notifier(&sender);
        built.notify_with(Arc::clone(&notify));
        if let Some(ears) = transport.ears() {
            built.hear_with(Arc::new(move |poses| ears.hear(poses)));
        }
        let noticing = sender.clone();
        transport.notify_with(Arc::new(move |notice| {
            let _ = noticing.send(move |animator: &mut Animator| animator.on_sound_notice(notice));
        }));
        match animator_stage::bake(notify) {
            Ok(bake) => built.attach_bake(bake),
            Err(error) => tracing::warn!(%error, "cannot start liquid bake"),
        }
        let render: SharedRender = Arc::new(Mutex::new(built));
        let sampling = Sampling::default();
        let viewport = Viewport3d::with_config(live_viewport());
        viewport.set_scene(animator_stage::StageScene::new(&stage, &render));
        let (shelves, problems) = Shelves::open(&preferences, &sender);
        let reference = reference::Referencing::new(transport.clock(), &sender);
        Self {
            cast: Cast::default(),
            subject: None,
            transport,
            timeline: Timeline::default(),
            stage,
            render,
            viewport,
            split: Ratio::new(RESTING_SPLIT),
            loading: Loading {
                opening,
                ..Loading::default()
            },
            notice: (!problems.is_empty()).then(|| Label::from(problems.join("\n"))),
            folder: None,
            physics,
            history: History::default(),
            undo_group: None,
            clipboard: None,
            held_at: None,
            curves: Curves::default(),
            channel: Channel::X,
            inspecting: preferences.layout() == Layout::Studio,
            mode: Mode::default(),
            modes: modes::Modes::default(),
            controls: Controls::default(),
            output: Output::new(preferences.clone()),
            sender,
            seat: None,
            undo_groups: 0,
            job: None,
            exporter: None,
            seen: None,
            pouring: Pouring {
                settings: preferences.liquid(),
                computing: true,
                naming: TextDocument::default(),
                named: None,
            },
            item_naming: props::ItemNaming::default(),
            layout: preferences.layout(),
            mmd: mmd::Mmd::default(),
            reference,
            preferences,
            morphing: Morphing::default(),
            workbench: Workbench::new(Arc::new(shared_library().clone())),
            shaders,
            compiler,
            look_plans: Plans::default(),
            backdrop_video: None,
            sampling,
            shader: ShaderEditor::default(),
            dock: Dock {
                tab: DockTab::default(),
                split: false,
                ratio: Ratio::new(RESTING_DOCK),
                stack: Ratio::new(RESTING_DOCK),
            },
            sound_board: SoundBoard::default(),
            preparing: FxHashSet::default(),
            garments: garments::Garments::default(),
            surface_pick: None,
            shelves,
            filing: Filing::default(),
            motion_export: None,
            refinery: refining::Refinery::default(),
        }
    }

    pub(crate) fn mode(&self) -> Mode {
        self.mode
    }

    pub(crate) fn set_mode(&mut self, mode: Mode) {
        if self.mode == mode {
            return;
        }
        self.mode = mode;
        self.controls.unfocus();
        self.cast.resheet(mode);
        self.timeline.pick(Default::default());
        self.stage.lock().release();
        self.refresh();
    }

    pub(crate) fn controls(&self) -> &Controls {
        &self.controls
    }

    pub(crate) fn controls_mut(&mut self) -> &mut Controls {
        &mut self.controls
    }

    pub(crate) fn is_easy_mode(&self) -> bool {
        self.mode == Mode::Easy && self.chosen_body().is_some()
    }

    pub(crate) fn chosen_body(&self) -> Option<&Arc<Body>> {
        let Some(Subject::Figure(id)) = self.subject else {
            return None;
        };
        self.cast.figure(id)?.body.as_ref()
    }

    fn eye(&self) -> Eye {
        self.cast.eye()
    }

    pub(crate) fn set_take(&mut self, id: FigureId, take: Arc<Take>) {
        let eye = self.eye();
        let mode = self.mode;
        let Some(figure) = self.cast.figure_mut(id) else {
            return;
        };
        let playback = Arc::new(match &figure.playback {
            Some(playback) => {
                playback.rebind(&figure.model, &figure.take, &take, figure.performer(), &eye)
            }
            None => TakePlayback::bind(&figure.model, &take, figure.performer(), &eye),
        });
        let before = std::mem::replace(&mut figure.take, take);
        let changed = figure.take.changed_from(&before);
        figure.playback = Some(Arc::clone(&playback));
        figure.retake(&before, mode);
        self.show_playback(id, playback, changed);
    }

    pub(super) fn show_playback(
        &mut self,
        id: FigureId,
        playback: Arc<TakePlayback>,
        changed: Option<u32>,
    ) {
        self.stage.lock().pose(id, Some(playback), changed);
        self.refinery.show_current(id);
    }

    fn rebake_gaze(&mut self) {
        let watching: Vec<FigureId> = self
            .cast
            .figures()
            .iter()
            .filter(|figure| figure.is_human() && figure.watches_camera())
            .map(|figure| figure.id)
            .collect();
        let eye = self.eye();
        for id in watching {
            let Some(figure) = self.cast.figure_mut(id) else {
                continue;
            };
            let Some((playback, from)) = figure
                .playback
                .as_ref()
                .and_then(|playback| playback.regazed(&eye))
            else {
                continue;
            };
            let playback = Arc::new(playback);
            figure.playback = Some(Arc::clone(&playback));
            self.show_playback(id, playback, Some(from));
        }
    }

    pub(crate) fn cast(&self) -> &Cast {
        &self.cast
    }

    pub(crate) fn subject(&self) -> Option<Subject> {
        self.subject
    }

    pub(crate) fn transport(&self) -> &Transport {
        &self.transport
    }

    pub(crate) fn timeline(&self) -> &Timeline {
        &self.timeline
    }

    pub(crate) fn stage(&self) -> &SharedStage {
        &self.stage
    }

    pub(crate) fn viewport(&self) -> &Viewport3d {
        &self.viewport
    }

    pub(crate) fn output(&self) -> &Output {
        &self.output
    }

    pub(crate) fn output_mut(&mut self) -> &mut Output {
        &mut self.output
    }

    pub(crate) fn split(&self) -> &Ratio {
        &self.split
    }

    pub(crate) fn is_loading(&self) -> bool {
        self.loading.busy || self.is_opening()
    }

    pub(crate) fn notice(&self) -> Option<&Label> {
        self.notice.as_ref()
    }

    pub(crate) fn has_camera(&self) -> bool {
        self.cast.camera().is_some()
    }

    pub(crate) fn start(&mut self) {
        self.refresh();
        self.start_filing();
        let opening = std::mem::take(&mut self.loading.opening);
        self.load(opening);
        self.offer();
    }

    fn offer(&mut self) {
        self.seat = assistant::seat(self.sender.clone(), self.seat_title());
    }

    pub(crate) fn documents(&self) -> Documents {
        Documents::of([(self.filing.path.clone(), self.is_modified())])
    }

    fn seat_title(&self) -> String {
        let figures = self.cast.figures();
        match figures.is_empty() {
            true => "Empty scene".to_owned(),
            false => figures
                .iter()
                .map(|figure| figure.name.as_str())
                .collect::<Vec<&str>>()
                .join(", "),
        }
    }

    pub(crate) fn focused(&mut self) {
        if let Some(seat) = &self.seat {
            seat.mark_active();
        }
        skip_view();
    }

    pub(crate) fn load(&mut self, paths: Vec<PathBuf>) {
        let (scenes, files): (Vec<PathBuf>, Vec<PathBuf>) =
            paths.into_iter().partition(|path| is_scene(path));
        match scenes.into_iter().next() {
            Some(scene) => self.ask_to_open_scene_file(scene, files),
            None => self.queue(Arriving::Files(files), Placement::Figure),
        }
    }

    pub(crate) fn dropped(offer: DragOffer) {
        spawn_blocking(
            move || {
                offer
                    .uris()
                    .iter()
                    .filter_map(|uri| rikka_open::uri_to_path(uri))
                    .collect::<Vec<PathBuf>>()
            },
            |animator: &mut Animator, paths| animator.load(paths),
        );
    }

    pub(crate) fn add(&self) {
        let sounds = SOUNDS.into_iter().fold(
            Filter::named(tr!("animator.add.sound_files").to_string()),
            Filter::mime_type,
        );
        let everything = with_packages(
            SOUNDS
                .into_iter()
                .chain(FIGURES)
                .chain(SCENES)
                .chain(MOTIONS)
                .chain(SCREEN_MEDIA)
                .chain([Motion::MIME, Scene::MIME])
                .fold(
                    Filter::named(tr!("animator.add.everything").to_string()),
                    Filter::mime_type,
                ),
        );
        let media = SCREEN_MEDIA.into_iter().fold(
            Filter::named(tr!("animator.add.screen_files").to_string()),
            Filter::mime_type,
        );
        let figures = model_filter();
        let motions = MOTIONS.into_iter().chain(SCENES).fold(
            Filter::named(tr!("animator.add.motion_files").to_string()),
            Filter::mime_type,
        );
        let chooser = Chooser::open(tr!("animator.add.title").to_string())
            .parent(window_identifier())
            .accept_label(tr!("animator.add.accept").to_string())
            .multiple(true)
            .filter(everything)
            .filter(figures)
            .filter(motions)
            .filter(
                Filter::named(tr!("animator.add.rikka_motion_files").to_string())
                    .mime_type(Motion::MIME),
            )
            .filter(Filter::named(tr!("animator.scene.files").to_string()).mime_type(Scene::MIME))
            .filter(sounds)
            .filter(media);
        self.run_chooser(chooser, Animator::load);
    }

    pub(crate) fn run_chooser(
        &self,
        chooser: Chooser,
        chosen: impl Fn(&mut Animator, Vec<PathBuf>) + 'static,
    ) {
        let chooser = match &self.folder {
            Some(folder) => chooser.current_folder(folder),
            None => chooser,
        };
        spawn_blocking(
            move || chooser.run(),
            move |animator: &mut Animator, response: rikka_dialog::Result<ChooserResponse>| {
                match response {
                    Ok(ChooserResponse::Files(paths)) => {
                        animator.folder = paths
                            .first()
                            .and_then(|path| path.parent())
                            .map(PathBuf::from);
                        chosen(animator, paths);
                    }
                    Ok(ChooserResponse::Cancelled) => skip_view(),
                    Err(error) => animator.notice = Some(Label::from(error.to_string())),
                }
            },
        );
    }

    fn next_load(&mut self) {
        if self.loading.busy {
            return;
        }
        let Some(batch) = self.loading.queue.pop_front() else {
            return;
        };
        self.loading.busy = true;
        self.loading.asked = batch.asked;
        let order = LoadRequest {
            arriving: batch.arriving,
            placement: batch.placement,
            target: self.load_target(),
            mode: self.mode,
            camera: self.camera_motion(),
            skeletons: self.cast.skeletons(),
            emitter: self.chosen_emitter().map(|emitter| emitter.id),
            uploads: self.stage.lock().uploads(),
        };
        spawn_blocking(
            move || arrival::load(order),
            |animator: &mut Animator, arrivals| animator.on_loaded(arrivals),
        );
    }

    fn load_target(&self) -> LoadTarget {
        match self.subject {
            Some(Subject::Figure(id)) => {
                self.cast.figure(id).map_or(LoadTarget::Camera, |figure| {
                    LoadTarget::Figure(FigureTarget::from_figure(figure))
                })
            }
            Some(subject @ (Subject::Stage | Subject::Item(_))) => {
                self.cast.prop(subject).map_or(LoadTarget::Camera, |track| {
                    LoadTarget::Prop(PropTarget::from_prop(&track.prop))
                })
            }
            _ => LoadTarget::Camera,
        }
    }

    pub(crate) fn on_loaded(&mut self, arrivals: Vec<Arrival>) {
        self.loading.busy = false;
        match self.loading.asked.take() {
            Some(asked) => self.land_import(*asked, arrivals),
            None => {
                for arrival in arrivals {
                    self.accept(arrival);
                }
            }
        }
        self.refresh();
        self.next_load();
    }

    fn accept(&mut self, arrival: Arrival) {
        match arrival {
            Arrival::Choose(choice) => self.choose(*choice),
            Arrival::Pick(package) => self.pick(package),
            Arrival::Rejected { file, rejection } => {
                self.notice = Some(wording::rejection(&file, &rejection));
            }
            arrival => self.land(arrival),
        }
    }

    fn land(&mut self, arrival: Arrival) {
        match arrival {
            Arrival::Figure {
                mut figure,
                prepared,
            } => {
                let id = figure.id;
                figure.resheet(self.mode);
                self.stage.lock().add_figure(&figure, prepared);
                self.cast.add_figure(figure);
                self.load_cloth(id);
                self.survey(id);
                self.subject = Some(Subject::Figure(id));
            }
            Arrival::Prop { prop, prepared } => self.accept_prop(prop, prepared),
            Arrival::Motion {
                figure,
                onto,
                incoming,
                take,
                playback,
            } => self.land_take(figure, &onto, &incoming, take, playback),
            Arrival::PropMotion {
                role,
                onto,
                incoming,
                take,
            } => self.land_prop_take(role, &onto, &incoming, take),
            Arrival::Camera {
                onto,
                incoming,
                motion,
            } => {
                let live = self.camera_motion();
                let after = match (&live, &onto) {
                    (Some(live), Some(onto)) if Arc::ptr_eq(live, onto) => motion,
                    (None, None) => motion,
                    (live, _) => {
                        Arc::new(incoming.onto(&live.as_deref().cloned().unwrap_or_default()))
                    }
                };
                self.replace(Subject::Camera, Some(SubjectMotion::Camera(after)));
            }
            Arrival::Sound { path, length } => self.add_sound_clip(path, length, None),
            Arrival::Media(media) => self.land_media(media),
            Arrival::SoundTrack(track) => self.land_sound_track(*track),
            Arrival::Look(look) => self.replace(Subject::Look, Some(SubjectMotion::Look(look))),
            Arrival::Emitter { emitter, replacing } => self.add_loaded_emitter(*emitter, replacing),
            Arrival::Wind(wind) => self.replace(Subject::Wind, Some(SubjectMotion::Wind(wind))),
            Arrival::Placed { file, kind, record } => self.land_placement(&file, kind, *record),
            Arrival::Choose(_) | Arrival::Pick(_) | Arrival::Rejected { .. } => {}
        }
    }

    fn land_take(
        &mut self,
        id: FigureId,
        onto: &Arc<Take>,
        incoming: &Incoming<Take>,
        take: Arc<Take>,
        playback: Arc<TakePlayback>,
    ) {
        let mode = self.mode;
        let Some(figure) = self.cast.figure_mut(id) else {
            return;
        };
        let before = Arc::clone(&figure.take);
        let after = match Arc::ptr_eq(&before, onto) {
            true => {
                figure.take = Arc::clone(&take);
                figure.playback = Some(Arc::clone(&playback));
                figure.resheet(mode);
                self.show_playback(id, playback, Some(0));
                take
            }
            false => {
                let take = Arc::new(incoming.onto(&before));
                self.set_take(id, Arc::clone(&take));
                take
            }
        };
        self.stage.lock().reset_physics();
        self.record(
            Subject::Figure(id),
            Edit::Replaced(Pair::new(
                Some(SubjectMotion::Take(before)),
                Some(SubjectMotion::Take(after)),
            )),
        );
        self.reconcile_modes();
    }

    fn relength(&mut self) {
        let motion = time_of(self.cast.last_key());
        self.transport.set_length(motion.max(self.sound_end()));
        self.timeline.set_length(self.transport.last_frame());
    }

    fn refresh(&mut self) {
        self.sync_sound();
        self.sync_sound_editor();
        self.relength();
        if self.subject.is_none() {
            self.subject = self.cast.subjects().first().copied();
        }
        let subject = self.subject;
        self.timeline.show(
            subject,
            subject.map_or_else(Arc::default, |subject| self.cast.sheet(subject)),
        );
        let mut stage = self.stage.lock();
        stage.follow_camera(subject == Some(Subject::Camera));
        stage.show_wind(subject == Some(Subject::Wind));
        stage.show_prop(subject.and_then(PropRole::of));
        stage.focus(match subject {
            Some(Subject::Figure(id)) => Some(id),
            Some(
                Subject::Stage
                | Subject::Item(_)
                | Subject::Emitter(_)
                | Subject::Camera
                | Subject::Look
                | Subject::Wind
                | Subject::Sound(_),
            )
            | None => None,
        });
        stage.set_look(Arc::clone(&self.cast.look().motion));
        stage.set_wind(Arc::clone(&self.cast.wind().motion));
        drop(stage);
        self.sync_props();
        self.sync_shaders();
        self.follow_sampling();
        self.fit_cloth();
        self.pour_liquids();
        self.sync_naming();
        self.sync_item_naming();
        if let Some(seat) = &self.seat {
            seat.set_title(self.seat_title());
        }
    }

    pub(crate) fn dismiss_notice(&mut self) {
        self.notice = None;
    }

    pub(crate) fn choose_subject(&mut self, subject: Subject) {
        if let Some(index) = self
            .cast
            .subjects()
            .iter()
            .position(|held| *held == subject)
        {
            self.choose_subject_at(index);
        }
    }

    pub(crate) fn choose_subject_at(&mut self, index: usize) {
        let Some(subject) = self.cast.subjects().get(index).copied() else {
            return;
        };
        match self.subject.replace(subject) {
            Some(Subject::Figure(left)) => self.stage.lock().highlight(left, &[]),
            Some(left @ (Subject::Stage | Subject::Item(_))) => {
                if let Some(track) = self.cast.prop(left) {
                    self.stage.lock().highlight_prop(track.prop.id, &[]);
                }
            }
            _ => {}
        }
        self.controls.unfocus();
        self.refresh();
    }

    pub(crate) fn remove_subject(&mut self) {
        let Some(subject) = self.subject else {
            return;
        };
        if let Subject::Emitter(_) | Subject::Stage | Subject::Item(_) = subject {
            self.replace(subject, None);
            return;
        }
        if let Subject::Sound(track) = subject {
            self.change_sound(&SoundEdit::RemoveTrack(track), None);
            return;
        }
        if subject == Subject::Look {
            self.in_undo_group(|animator| {
                animator.reset_look(LookPart::World, Starter::Bare);
                animator.reset_look(LookPart::Composite, Starter::Bare);
            });
            return;
        }
        match subject {
            Subject::Figure(id) => self.dismiss_figure(id),
            subject => {
                self.history.forget(subject);
                self.put(subject, None);
            }
        }
    }

    pub(super) fn dismiss_figure(&mut self, id: FigureId) {
        self.history.forget(Subject::Figure(id));
        let next = self.cast.dismiss(id);
        if self
            .subject
            .is_none_or(|subject| subject == Subject::Figure(id))
        {
            self.subject = next;
        }
        self.stage.lock().dismiss(id);
        self.forget_twin(id);
        self.refinery.forget(id);
        self.refresh();
    }

    pub(crate) fn clear_motion(&mut self) {
        match self.subject {
            Some(subject @ Subject::Figure(_)) => {
                self.update::<Take>(subject, |take| {
                    *take = Take {
                        outfit: take.outfit.dressing(),
                        ..Take::default()
                    };
                });
                self.stage.lock().reset_physics();
            }
            Some(subject) if PropRole::of(subject).is_some() => self.clear_prop_motion(subject),
            Some(Subject::Sound(track)) => self.clear_sound_keys(track),
            _ => {}
        }
    }

    pub(crate) fn play_pause(&mut self) {
        self.drop_world_drafts();
        self.transport.toggle();
        if self.transport.is_playing() {
            every_keyed(TICKING, TICK, |animator: &mut Animator| animator.on_tick());
        }
    }

    fn on_tick(&mut self) {
        match self.transport.sync() {
            PlaybackState::Running => self.timeline.follow(self.transport.frame()),
            PlaybackState::Ended => cancel(TICKING),
        }
        self.track_view();
    }

    pub(crate) fn step(&mut self, frames: i64) {
        self.drop_world_drafts();
        self.transport.step(frames);
        self.timeline.follow(self.transport.frame());
        self.track_view();
    }

    pub(crate) fn go_to(&mut self, frame: u32) {
        self.drop_world_drafts();
        self.transport.seek_frame(frame);
        self.timeline.follow(self.transport.frame());
        self.track_view();
    }

    pub(crate) fn choose_models(&self) {
        self.choose_placed(tr!("animator.add.figure_title"), Placement::Figure);
    }

    pub(crate) fn go_to_end(&mut self) {
        self.go_to(self.transport.last_frame());
    }

    pub(crate) fn go_to_key(&mut self, forward: bool) {
        let Some(subject) = self.subject else {
            return;
        };
        let sheet = self.cast.sheet(subject);
        let frame = self.transport.frame();
        let target = match forward {
            true => sheet.next_key(frame),
            false => sheet.previous_key(frame),
        };
        if let Some(key) = target {
            if self.transport.is_playing() {
                self.transport.pause();
            }
            self.go_to(key);
        }
    }

    pub(crate) fn toggle_repeat(&mut self) {
        self.transport.set_repeat(!self.transport.repeats());
    }

    pub(crate) fn set_monitor_volume(&mut self, volume: f32) {
        self.transport.set_monitor_volume(volume);
    }

    pub(crate) fn zoom(&mut self, closer: bool) {
        self.timeline.zoom_by(match closer {
            true => ZOOM_STEP,
            false => ZOOM_STEP.recip(),
        });
        skip_view();
    }

    pub(crate) fn zoom_to_fit(&mut self) {
        self.timeline.fit();
        skip_view();
    }

    pub(crate) fn is_inspector_open(&self) -> bool {
        self.inspecting
    }

    pub(crate) fn toggle_inspector(&mut self) {
        with_animation(rikka_ui::Motion::Standard, || {
            self.inspecting = !self.inspecting;
        });
    }

    pub(crate) fn is_physics_enabled(&self) -> bool {
        self.physics
    }

    pub(crate) fn set_physics(&mut self, physics: bool) {
        self.physics = physics;
        self.stage.lock().set_physics(physics);
    }

    pub(crate) fn reset_physics(&mut self) {
        self.stage.lock().reset_physics();
    }

    pub(crate) fn rest_view(&mut self) {
        self.stage.lock().rest();
    }

    pub(crate) fn frame_all(&mut self) {
        self.stage.lock().frame_all();
    }

    pub(crate) fn dock(&self) -> &Dock {
        &self.dock
    }

    pub(crate) fn toggle_node_dock(&mut self) {
        let shown = self.dock.shows_nodes();
        self.dock.split = false;
        self.dock.tab = match shown {
            true => DockTab::Timeline,
            false => DockTab::Nodes,
        };
        self.sync_speakers();
    }

    pub(crate) fn toggle_sound_dock(&mut self) {
        let shown = self.dock.shows_sound();
        self.dock.split = false;
        self.dock.tab = match shown {
            true => DockTab::Timeline,
            false => DockTab::Sound,
        };
        self.sync_speakers();
    }

    pub(crate) fn show_dock(&mut self, tab: DockTab) {
        self.dock.tab = tab;
        self.sync_speakers();
    }

    pub(crate) fn split_dock(&mut self) {
        self.dock.split = !self.dock.split;
        self.sync_speakers();
    }
}

pub(crate) fn live_viewport() -> ViewportConfig {
    ViewportConfig::default().identity(false)
}

impl StudioCore for Animator {
    fn cast(&self) -> &Cast {
        Animator::cast(self)
    }

    fn chosen_body(&self) -> Option<&Arc<Body>> {
        Animator::chosen_body(self)
    }

    fn controls(&self) -> &Controls {
        Animator::controls(self)
    }

    fn controls_mut(&mut self) -> &mut Controls {
        Animator::controls_mut(self)
    }

    fn is_easy_mode(&self) -> bool {
        Animator::is_easy_mode(self)
    }

    fn is_physics_enabled(&self) -> bool {
        Animator::is_physics_enabled(self)
    }

    fn mode(&self) -> Mode {
        Animator::mode(self)
    }

    fn reset_physics(&mut self) {
        Animator::reset_physics(self);
    }

    fn set_physics(&mut self, physics: bool) {
        Animator::set_physics(self, physics);
    }

    fn subject(&self) -> Option<Subject> {
        Animator::subject(self)
    }

    fn transport(&self) -> &Transport {
        Animator::transport(self)
    }
}

pub(crate) fn studio<'a>(
    access: &'a mut StateAccess<'_>,
) -> Option<&'a mut (dyn Studio + 'static)> {
    access
        .get::<Animator>()
        .map(|animator| animator as &mut (dyn Studio + 'static))
}

pub(crate) fn shelving<'a>(
    access: &'a mut StateAccess<'_>,
) -> Option<&'a mut (dyn Shelving + 'static)> {
    access
        .get::<Animator>()
        .map(|animator| animator as &mut (dyn Shelving + 'static))
}

pub(crate) fn workshop<'a>(
    access: &'a mut StateAccess<'_>,
) -> Option<&'a mut (dyn Workshop + 'static)> {
    access
        .get::<Animator>()
        .map(|animator| animator as &mut (dyn Workshop + 'static))
}
