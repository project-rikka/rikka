use std::path::{Path, PathBuf};
use std::sync::Arc;

use animator_body::{Body, Faces};
use animator_cast::{
    Eye, Figure, FigureId, LoadedFigure, LoadedProp, Performer, Prop, PropRole, Reforming,
    Skeleton, TakePlayback, read_model, reformed,
};
use animator_document::{Motion, PropRecord};
use animator_fit::Physique;
use animator_fluid::{Emitter, EmitterId};
use animator_library::Format;
use animator_look::{Look, shared_library};
use animator_motion::{CameraMotion, Clip, Incoming, Merge, Mode, Take, Target};
use animator_prop::{PropKind, PropSource};
use animator_sound::SoundTrack;
use animator_wind::WindMotion;
use rikka_model::mmd::{Pmx, Vmd};
use rikka_model::rk3d::BODY;
use rikka_model::vrm::Vrm;
use rikka_model::{ImportOptions, Member, Model, ModelFile, registry};
use rikka_model_gpu::Prepared;
use rikka_physics_tailor::ClothSettings;
use rikka_renderer::Uploads;
use rikka_types::CancelToken;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FileKind {
    Figure,
    Scene,
    Package,
    Motion,
    RikkaMotion,
    Sound,
    Media,
    Unknown,
}

fn classify(path: &Path) -> FileKind {
    match registry().container_for(path) {
        Some(_) => FileKind::Package,
        None => kind_of(Format::from_path(path)),
    }
}

fn classify_model(file: &ModelFile) -> FileKind {
    kind_of(Format::of_model(file))
}

fn kind_of(format: Option<Format>) -> FileKind {
    match format {
        Some(Format::Pmx | Format::Vrm | Format::Rk3d) => FileKind::Figure,
        Some(
            Format::Fbx
            | Format::Gltf
            | Format::Glb
            | Format::Vrma
            | Format::Bvh
            | Format::Blend
            | Format::Stl,
        ) => FileKind::Scene,
        Some(Format::Vmd) => FileKind::Motion,
        Some(Format::Motion) => FileKind::RikkaMotion,
        Some(Format::Sound(_)) => FileKind::Sound,
        Some(Format::Video(_) | Format::Image(_)) => FileKind::Media,
        None => FileKind::Unknown,
    }
}

#[derive(Debug)]
pub(crate) struct FigureTarget {
    pub(crate) id: FigureId,
    pub(crate) model: Arc<Model>,
    pub(crate) body: Option<Arc<Body>>,
    pub(crate) faces: Arc<Faces>,
    pub(crate) physique: Option<Arc<Physique>>,
    pub(crate) take: Arc<Take>,
}

impl FigureTarget {
    pub(crate) fn from_figure(figure: &Figure) -> Self {
        Self {
            id: figure.id,
            model: Arc::clone(&figure.model),
            body: figure.body.clone(),
            faces: Arc::clone(&figure.faces),
            physique: figure.physique.clone(),
            take: Arc::clone(&figure.take),
        }
    }

    pub(crate) fn performer(&self) -> Performer<'_> {
        Performer {
            body: self.body.as_ref(),
            physique: self.physique.as_ref(),
            faces: &self.faces,
        }
    }

    fn target(&self) -> Target<'_> {
        Target {
            model: &self.model,
            body: self.body.as_deref(),
            faces: &self.faces,
        }
    }
}

#[derive(Debug)]
pub(crate) struct PropTarget {
    pub(crate) role: PropRole,
    pub(crate) model: Arc<Model>,
    pub(crate) faces: Arc<Faces>,
    pub(crate) take: Arc<Take>,
}

impl PropTarget {
    pub(crate) fn from_prop(prop: &Prop) -> Self {
        Self {
            role: prop.role(),
            model: Arc::clone(&prop.model),
            faces: Arc::clone(&prop.faces),
            take: Arc::clone(&prop.take),
        }
    }

    fn target(&self) -> Target<'_> {
        Target {
            model: &self.model,
            body: None,
            faces: &self.faces,
        }
    }
}

#[derive(Debug)]
pub(crate) enum LoadTarget {
    Camera,
    Figure(FigureTarget),
    Prop(PropTarget),
}

impl LoadTarget {
    fn motion_target(&self) -> Option<Target<'_>> {
        match self {
            Self::Camera => None,
            Self::Figure(figure) => Some(figure.target()),
            Self::Prop(prop) => Some(prop.target()),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Placement {
    #[default]
    Figure,
    Stage,
    Accessory,
}

impl Placement {
    fn kind(self) -> Option<PropKind> {
        match self {
            Self::Figure => None,
            Self::Stage => Some(PropKind::Stage),
            Self::Accessory => Some(PropKind::Accessory),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Usage {
    Figure { clip: Option<usize> },
    Motion { clip: usize },
}

#[derive(Debug)]
pub(crate) struct Settled {
    pub(crate) file: ModelFile,
    pub(crate) model: Arc<Model>,
    pub(crate) usage: Usage,
}

#[derive(Debug)]
pub(crate) enum Arriving {
    Files(Vec<PathBuf>),
    Models(Vec<ModelFile>),
    Settled(Settled),
}

impl Arriving {
    pub(crate) fn is_empty(&self) -> bool {
        match self {
            Self::Files(paths) => paths.is_empty(),
            Self::Models(files) => files.is_empty(),
            Self::Settled(_) => false,
        }
    }
}

#[derive(Debug)]
pub(crate) struct LoadRequest {
    pub(crate) arriving: Arriving,
    pub(crate) placement: Placement,
    pub(crate) target: LoadTarget,
    pub(crate) mode: Mode,
    pub(crate) camera: Option<Arc<CameraMotion>>,
    pub(crate) skeletons: Vec<(String, Arc<Skeleton>)>,
    pub(crate) emitter: Option<EmitterId>,
    pub(crate) uploads: Option<Uploads>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ClipSummary {
    pub(crate) name: String,
    pub(crate) seconds: f32,
}

#[derive(Debug)]
pub(crate) struct Choice {
    pub(crate) file: ModelFile,
    pub(crate) model: Arc<Model>,
    pub(crate) clips: Vec<ClipSummary>,
    pub(crate) figure: bool,
}

impl Choice {
    fn new(file: ModelFile, model: Model) -> Self {
        let clips = model
            .animations
            .iter()
            .map(|animation| ClipSummary {
                name: animation.name.clone(),
                seconds: animation.duration(),
            })
            .collect();
        Self {
            file,
            figure: !model.meshes.is_empty(),
            model: Arc::new(model),
            clips,
        }
    }

    pub(crate) fn file_name(&self) -> String {
        self.file.file_name()
    }
}

#[derive(Debug)]
pub(crate) struct Package {
    pub(crate) path: PathBuf,
    pub(crate) members: Vec<Member>,
    pub(crate) preferred: usize,
    pub(crate) placement: Placement,
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum ReadError {
    #[error("cannot import the file")]
    Import(#[from] rikka_model::Error),
    #[error("cannot read the file")]
    Io(#[from] std::io::Error),
    #[error("cannot read the cloth settings")]
    ClothSettings(#[from] rikka_physics_tailor::Error),
    #[error("cannot read the Rikka motion")]
    Motion(#[from] animator_document::Error),
    #[error("cannot use the look")]
    Look(#[from] animator_look::Error),
    #[error("cannot read the sound")]
    Sound(#[from] animator_transport::Error),
    #[error("cannot take the garment from its model")]
    Garment(#[from] animator_garment::Error),
    #[error("cannot read the video")]
    Video(#[from] rikka_video::Error),
    #[error("cannot read the picture")]
    Picture(#[from] rikka_image::Error),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum MediaKind {
    Video { sound: Option<f64> },
    Picture,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Media {
    pub(crate) path: PathBuf,
    pub(crate) kind: MediaKind,
    pub(crate) aspect: f32,
}

pub(crate) fn probe_media(path: &Path) -> Result<Media, ReadError> {
    let aspect = |width: u32, height: u32| width as f32 / height.max(1) as f32;
    match Format::from_path(path) {
        Some(Format::Image(_)) => {
            let (width, height) = rikka_image::read(path).probe()?.dimensions();
            Ok(Media {
                path: path.to_path_buf(),
                kind: MediaKind::Picture,
                aspect: aspect(width, height),
            })
        }
        _ => {
            let info = rikka_video::probe(path)?;
            let sound = match info.has_audio {
                true => Some(animator_transport::probe(path)?.length),
                false => None,
            };
            Ok(Media {
                path: path.to_path_buf(),
                kind: MediaKind::Video { sound },
                aspect: aspect(info.width, info.height),
            })
        }
    }
}

#[derive(Debug)]
pub(crate) enum Rejection {
    Unreadable(ReadError),
    Unsupported,
    NoMotion,
    NoModel,
    NeedsFigure,
    NeedsCamera,
    NeedsStage,
    NeedsItem,
    NoSkeleton,
    BodyMismatch,
    Unmatched,
}

#[derive(Debug)]
pub(crate) enum Arrival {
    Figure {
        figure: Figure,
        prepared: Prepared,
    },
    Prop {
        prop: Prop,
        prepared: Prepared,
    },
    Motion {
        figure: FigureId,
        onto: Arc<Take>,
        incoming: Box<Incoming<Take>>,
        take: Arc<Take>,
        playback: Arc<TakePlayback>,
    },
    PropMotion {
        role: PropRole,
        onto: Arc<Take>,
        incoming: Box<Incoming<Take>>,
        take: Arc<Take>,
    },
    Camera {
        onto: Option<Arc<CameraMotion>>,
        incoming: Box<Incoming<CameraMotion>>,
        motion: Arc<CameraMotion>,
    },
    Sound {
        path: PathBuf,
        length: f64,
    },
    Media(Media),
    SoundTrack(Box<SoundTrack>),
    Look(Arc<Look>),
    Emitter {
        emitter: Box<Emitter>,
        replacing: Option<EmitterId>,
    },
    Wind(Arc<WindMotion>),
    Placed {
        file: String,
        kind: PropKind,
        record: Box<PropRecord>,
    },
    Choose(Box<Choice>),
    Pick(Package),
    Rejected {
        file: String,
        rejection: Rejection,
    },
}

struct Loader {
    arrivals: Vec<Arrival>,
    placement: Placement,
    target: LoadTarget,
    mode: Mode,
    emitter: Option<EmitterId>,
    posed: Option<Incoming<Take>>,
    filmed: Option<Incoming<CameraMotion>>,
    sounds: Vec<PathBuf>,
    media: Vec<PathBuf>,
    uploads: Option<Uploads>,
}

pub(crate) fn load(order: LoadRequest) -> Vec<Arrival> {
    let mut loader = Loader {
        arrivals: Vec::new(),
        placement: order.placement,
        target: order.target,
        mode: order.mode,
        emitter: order.emitter,
        posed: None,
        filmed: None,
        sounds: Vec::new(),
        media: Vec::new(),
        uploads: order.uploads,
    };
    match order.arriving {
        Arriving::Files(paths) => {
            let mut sorted: Vec<(FileKind, PathBuf)> = paths
                .into_iter()
                .map(|path| (classify(&path), path))
                .collect();
            sorted.sort_by_key(|(sort, _)| *sort as u8);
            for (sort, path) in sorted {
                loader.arrive(sort, path);
            }
        }
        Arriving::Models(files) => {
            for file in files {
                let sort = classify_model(&file);
                loader.model(sort, file);
            }
        }
        Arriving::Settled(settled) => loader.settle(settled),
    }
    loader.finish(order.camera, order.skeletons)
}

impl Loader {
    fn reject(&mut self, path: &Path, rejection: Rejection) {
        self.reject_file(rikka_format::display_file_name(path), rejection);
    }

    fn reject_model(&mut self, file: &ModelFile, rejection: Rejection) {
        self.reject_file(file.file_name(), rejection);
    }

    fn reject_file(&mut self, file: String, rejection: Rejection) {
        self.arrivals.push(Arrival::Rejected { file, rejection });
    }

    fn settle(&mut self, settled: Settled) {
        match settled.usage {
            Usage::Figure { clip } => {
                let model = Arc::unwrap_or_clone(settled.model);
                self.figure(&settled.file, model, clip);
            }
            Usage::Motion { clip } => self.clip(&settled.file, settled.model, clip),
        }
    }

    fn arrive(&mut self, sort: FileKind, path: PathBuf) {
        match sort {
            FileKind::Figure | FileKind::Scene => self.model(sort, ModelFile::new(path)),
            FileKind::Package => self.package(path),
            FileKind::Motion => match read_motion(&path) {
                Ok(motion) => self.vmd(&path, motion),
                Err(rejection) => self.reject(&path, rejection),
            },
            FileKind::RikkaMotion => match read_rikka_motion(&path) {
                Ok(motion) => self.rikka_motion(&path, motion),
                Err(rejection) => self.reject(&path, rejection),
            },
            FileKind::Sound => self.sounds.push(path),
            FileKind::Media => self.media.push(path),
            FileKind::Unknown => self.reject(&path, Rejection::Unsupported),
        }
    }

    fn model(&mut self, sort: FileKind, file: ModelFile) {
        let model = match sort {
            FileKind::Figure | FileKind::Scene => read_model(&file).map_err(ReadError::from),
            _ => return self.reject_model(&file, Rejection::Unsupported),
        };
        let model = match model {
            Ok(model) => model,
            Err(error) => return self.reject_model(&file, Rejection::Unreadable(error)),
        };
        match (sort, self.placement.kind()) {
            (_, Some(kind)) => self.prop(&file, model, kind),
            (FileKind::Figure, None) => self.figure(&file, model, None),
            (_, None) => self.scene(file, model),
        }
    }

    fn package(&mut self, path: PathBuf) {
        let members = registry()
            .container_for(&path)
            .map(|container| container.members(&path, &CancelToken::new()));
        match members {
            Some(Ok(members)) => match members.entries() {
                [] => self.reject(&path, Rejection::NoModel),
                [member] => {
                    let file = ModelFile::new(path).with_member(&member.name);
                    self.model(classify_model(&file), file);
                }
                entries => self.arrivals.push(Arrival::Pick(Package {
                    path,
                    members: entries.to_vec(),
                    preferred: members.preferred().unwrap_or(0),
                    placement: self.placement,
                })),
            },
            Some(Err(error)) => self.reject(&path, Rejection::Unreadable(error.into())),
            None => self.reject(&path, Rejection::Unsupported),
        }
    }

    fn scene(&mut self, file: ModelFile, model: Model) {
        match (model.meshes.is_empty(), model.animations.len()) {
            (false, 0) => self.figure(&file, model, None),
            (true, 0) => self.reject_model(&file, Rejection::NoMotion),
            (true, 1) => self.clip(&file, Arc::new(model), 0),
            _ => self
                .arrivals
                .push(Arrival::Choose(Box::new(Choice::new(file, model)))),
        }
    }

    fn prop(&mut self, file: &ModelFile, model: Model, kind: PropKind) {
        if model.meshes.is_empty() {
            return self.reject_model(file, Rejection::NoModel);
        }
        let name = model_name(&model, file);
        let LoadedProp { prop, prepared } = Prop::load(
            kind,
            name,
            model,
            Some(PropSource::File(file.clone())),
            self.uploads.as_ref(),
        );
        self.target = LoadTarget::Prop(PropTarget::from_prop(&prop));
        self.posed = None;
        self.arrivals.push(Arrival::Prop { prop, prepared });
    }

    fn figure(&mut self, file: &ModelFile, model: Model, clip: Option<usize>) {
        let name = model_name(&model, file);
        let sibling = file.sibling_path();
        let (cloth_settings, sidecar_error) = match ClothSettings::load_for_model(&sibling) {
            Ok(cloth_settings) => (cloth_settings, None),
            Err(error) => (ClothSettings::new(), Some(ReadError::from(error))),
        };
        let loaded: LoadedFigure = Figure::load(
            name,
            model,
            Some(file.clone()),
            cloth_settings,
            self.uploads.as_ref(),
        );
        self.target = LoadTarget::Figure(FigureTarget::from_figure(&loaded.figure));
        self.posed = None;
        self.arrivals.push(Arrival::Figure {
            figure: loaded.figure,
            prepared: loaded.prepared,
        });
        if loaded.mapping_error.is_some() {
            self.reject_model(file, Rejection::NoSkeleton);
        }
        if let Some(error) = sidecar_error {
            self.reject(
                &ClothSettings::sidecar_path(&sibling),
                Rejection::Unreadable(error),
            );
        }
        if let (Some(clip), LoadTarget::Figure(target)) = (clip, &self.target) {
            let model = Arc::clone(&target.model);
            self.clip(file, model, clip);
        }
    }

    fn clip(&mut self, file: &ModelFile, model: Arc<Model>, index: usize) {
        let clip = match &self.target {
            LoadTarget::Camera => {
                return self.reject_model(file, Rejection::NeedsFigure);
            }
            LoadTarget::Figure(target) if Arc::ptr_eq(&model, &target.model) => {
                Clip::with_body(model, index, target.body.clone())
            }
            LoadTarget::Figure(_) | LoadTarget::Prop(_) => Clip::new(model, index),
        };
        let (Some(clip), Some(target)) = (clip, self.target.motion_target()) else {
            return self.reject_model(file, Rejection::NoMotion);
        };
        let arriving = Take::from_clip(target, &clip);
        match arriving.is_still() {
            true => self.reject_model(file, Rejection::Unmatched),
            false => gather(&mut self.posed, Incoming::merging(arriving)),
        }
    }

    fn vmd(&mut self, path: &Path, motion: Vmd) {
        let (body, lens) = split(motion);
        let moves_figure = !is_empty(&body);
        let moves_camera = !lens.is_empty();
        match (self.target.motion_target(), moves_figure, moves_camera) {
            (None, _, true) => gather(&mut self.filmed, Incoming::merging(lens)),
            (Some(target), true, _) => {
                let exact = match self.mode {
                    Mode::Detail => Take::from_vmd_bones(target, &body),
                    Mode::Easy => None,
                };
                let arriving = exact.unwrap_or_else(|| Take::from_vmd(target, body));
                match arriving.is_still() {
                    true => self.reject(path, Rejection::Unmatched),
                    false => gather(&mut self.posed, Incoming::merging(arriving)),
                }
            }
            (None, true, false) => self.reject(path, Rejection::NeedsFigure),
            (Some(_), false, true) => self.reject(path, Rejection::NeedsCamera),
            (_, false, false) => self.reject(path, Rejection::NoMotion),
        }
    }

    fn rikka_motion(&mut self, path: &Path, motion: Motion) {
        match motion {
            Motion::Figure(take) => match &self.target {
                LoadTarget::Figure(target) if target.body.is_none() && take.human.is_some() => {
                    self.reject(path, Rejection::BodyMismatch);
                }
                LoadTarget::Prop(_) if take.human.is_some() => {
                    self.reject(path, Rejection::BodyMismatch);
                }
                LoadTarget::Figure(_) | LoadTarget::Prop(_) => {
                    gather(&mut self.posed, Incoming::replacing(*take));
                }
                LoadTarget::Camera => self.reject(path, Rejection::NeedsFigure),
            },
            Motion::Camera(lens) => match self.target {
                LoadTarget::Camera => gather(&mut self.filmed, Incoming::replacing(*lens)),
                LoadTarget::Figure(_) | LoadTarget::Prop(_) => {
                    self.reject(path, Rejection::NeedsCamera);
                }
            },
            Motion::Look(look) => match settle_look(*look, path) {
                Ok(look) => self.arrivals.push(Arrival::Look(Arc::new(look))),
                Err(error) => self.reject(path, Rejection::Unreadable(error.into())),
            },
            Motion::Fluid(loaded) => self.arrivals.push(Arrival::Emitter {
                emitter: loaded,
                replacing: self.emitter.take(),
            }),
            Motion::Wind(wind) => self.arrivals.push(Arrival::Wind(Arc::new(*wind))),
            Motion::Stage(record) => self.arrivals.push(Arrival::Placed {
                file: rikka_format::display_file_name(path),
                kind: PropKind::Stage,
                record,
            }),
            Motion::Item(record) => self.arrivals.push(Arrival::Placed {
                file: rikka_format::display_file_name(path),
                kind: PropKind::Accessory,
                record,
            }),
            Motion::Sound(track) => self.arrivals.push(Arrival::SoundTrack(track)),
        }
    }

    fn finish(
        mut self,
        camera: Option<Arc<CameraMotion>>,
        skeletons: Vec<(String, Arc<Skeleton>)>,
    ) -> Vec<Arrival> {
        let filmed = self.filmed.take().map(|incoming| {
            let motion = Arc::new(incoming.onto(&camera.as_deref().cloned().unwrap_or_default()));
            (incoming, motion)
        });
        let eye = Eye::new(
            filmed
                .as_ref()
                .map(|(_, motion)| motion)
                .or(camera.as_ref())
                .cloned(),
            skeletons,
        );
        if let Some(incoming) = self.posed.take() {
            match self.target {
                LoadTarget::Figure(figure) => {
                    let performer = figure.performer();
                    let reforming = Reforming {
                        model: &figure.model,
                        performer,
                        eye: &eye,
                        bake: None,
                    };
                    let incoming =
                        incoming.map(|take| reformed(&take, self.mode, reforming).unwrap_or(take));
                    let take = Arc::new(incoming.onto(&figure.take));
                    self.arrivals.push(Arrival::Motion {
                        figure: figure.id,
                        playback: Arc::new(TakePlayback::bind(
                            &figure.model,
                            &take,
                            performer,
                            &eye,
                        )),
                        onto: Arc::clone(&figure.take),
                        incoming: Box::new(incoming),
                        take,
                    });
                }
                LoadTarget::Prop(PropTarget {
                    role, take: onto, ..
                }) => {
                    let take = Arc::new(incoming.onto(&onto));
                    self.arrivals.push(Arrival::PropMotion {
                        role,
                        onto,
                        incoming: Box::new(incoming),
                        take,
                    });
                }
                LoadTarget::Camera => {}
            }
        }
        if let Some((incoming, motion)) = filmed {
            self.arrivals.push(Arrival::Camera {
                onto: camera,
                incoming: Box::new(incoming),
                motion,
            });
        }
        for path in self.sounds {
            self.arrivals.push(match animator_transport::probe(&path) {
                Ok(probe) => Arrival::Sound {
                    path,
                    length: probe.length,
                },
                Err(error) => Arrival::Rejected {
                    file: rikka_format::display_file_name(&path),
                    rejection: Rejection::Unreadable(error.into()),
                },
            });
        }
        for path in self.media {
            self.arrivals.push(match probe_media(&path) {
                Ok(media) => Arrival::Media(media),
                Err(error) => Arrival::Rejected {
                    file: rikka_format::display_file_name(&path),
                    rejection: Rejection::Unreadable(error),
                },
            });
        }
        self.arrivals
    }
}

fn gather<M: Merge>(gathered: &mut Option<Incoming<M>>, next: Incoming<M>) {
    match gathered {
        Some(incoming) => incoming.then(next),
        None => *gathered = Some(next),
    }
}

fn model_name(model: &Model, file: &ModelFile) -> String {
    match (declared_name(model), outfit_of(file)) {
        (Some(name), Some(outfit)) => format!("{name} ({outfit})"),
        (Some(name), None) => name.to_owned(),
        (None, _) => file.stem(),
    }
}

fn outfit_of(file: &ModelFile) -> Option<String> {
    let name = file.member().filter(|name| *name != BODY)?;
    if Format::of_model(file) != Some(Format::Rk3d) {
        return None;
    }
    let members = registry()
        .container_for(file.path())?
        .members(file.path(), &CancelToken::new())
        .ok()?;
    let outfits = || {
        members
            .entries()
            .iter()
            .filter(|member| member.name != BODY)
    };
    let worn = outfits().find(|member| member.name == name)?;
    (outfits().count() > 1).then(|| worn.label.clone())
}

fn declared_name(model: &Model) -> Option<&str> {
    model
        .extensions
        .get::<Pmx>()
        .map(|pmx| pmx.name.as_str())
        .or_else(|| {
            model
                .extensions
                .get::<Vrm>()
                .map(|vrm| vrm.meta.name.as_str())
        })
        .map(str::trim)
        .filter(|name| !name.is_empty())
}

fn read_motion(path: &Path) -> Result<Vmd, Rejection> {
    let bytes = std::fs::read(path).map_err(|error| Rejection::Unreadable(error.into()))?;
    Vmd::read(&bytes, &ImportOptions::default())
        .map_err(|error| Rejection::Unreadable(error.into()))
}

fn read_rikka_motion(path: &Path) -> Result<Motion, Rejection> {
    Motion::load(path).map_err(|error| Rejection::Unreadable(error.into()))
}

fn settle_look(mut look: Look, path: &Path) -> Result<Look, animator_look::Error> {
    let folder = path.parent().unwrap_or(Path::new(""));
    look.map_assets(shared_library(), |asset| {
        match Path::new(asset).is_relative() {
            true => folder.join(asset).to_string_lossy().into_owned(),
            false => asset.to_owned(),
        }
    })?;
    Ok(look)
}

fn split(motion: Vmd) -> (Vmd, CameraMotion) {
    let Vmd {
        model,
        bones,
        morphs,
        cameras,
        properties,
        ..
    } = motion;
    (
        Vmd {
            model,
            bones,
            morphs,
            properties,
            ..Vmd::default()
        },
        cameras.into_iter().collect(),
    )
}

fn is_empty(motion: &Vmd) -> bool {
    motion.bones.is_empty() && motion.morphs.is_empty() && motion.properties.is_empty()
}
