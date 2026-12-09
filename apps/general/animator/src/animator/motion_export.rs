use std::path::{Path, PathBuf};
use std::sync::Arc;

use animator_cast::Subject;
use animator_document::Motion;
use animator_look::shared_library;
use animator_motion_export::{
    EmitterSource, FigureSource, LookSource, MotionFormat, Options, Piece, PieceKind, PropSource,
    Reason, SceneSource, export, is_humanoid,
};
use rikka_app::prelude::*;
use rikka_dialog::{Chooser, ChooserResponse, Filter};
use rikka_model::mmd::Pmx;

use crate::animator::Animator;
use crate::animator::serving::ServeError;
use crate::wording;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    Subject(Subject),
    Scene,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Exported {
    Rikka,
    Model(MotionFormat),
}

impl Exported {
    pub(crate) fn extension(self) -> &'static str {
        match self {
            Self::Rikka => Motion::EXTENSION,
            Self::Model(format) => format.extension(),
        }
    }

    pub(crate) fn name(self) -> Label {
        match self {
            Self::Rikka => tr!("animator.add.rikka_motion_files"),
            Self::Model(format) => Label::from(format.name()),
        }
    }

    pub(crate) fn named(extension: &str) -> Option<Self> {
        match extension.eq_ignore_ascii_case(Motion::EXTENSION) {
            true => Some(Self::Rikka),
            false => MotionFormat::ALL
                .into_iter()
                .find(|format| format.extension().eq_ignore_ascii_case(extension))
                .map(Self::Model),
        }
    }

    pub(crate) fn holds(self, kind: PieceKind) -> Result<(), Reason> {
        match self {
            Self::Rikka => Ok(()),
            Self::Model(format) => format.holds(kind),
        }
    }

    fn filter(self) -> Filter {
        match self {
            Self::Rikka => Filter::named(self.name().to_string()).mime_type(Motion::MIME),
            Self::Model(format) => {
                Filter::named(format.name().to_owned()).pattern(format!("*.{}", format.extension()))
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Offer {
    pub(crate) format: Exported,
    pub(crate) held: Result<(), Reason>,
}

pub(crate) fn offers(kind: PieceKind) -> Vec<Offer> {
    let rikka = (kind != PieceKind::Scene).then_some(Exported::Rikka);
    rikka
        .into_iter()
        .chain(MotionFormat::ALL.into_iter().map(Exported::Model))
        .map(|format| Offer {
            format,
            held: format.holds(kind),
        })
        .collect()
}

#[derive(Debug)]
pub(crate) struct MotionExporting {
    targets: Vec<(Target, PieceKind)>,
    chosen: usize,
    format: Exported,
    meshes: bool,
    asking: bool,
}

impl MotionExporting {
    pub(crate) fn targets(&self) -> impl Iterator<Item = Target> + '_ {
        self.targets.iter().map(|(target, _)| *target)
    }

    pub(crate) fn chosen(&self) -> usize {
        self.chosen
    }

    pub(crate) fn target(&self) -> Target {
        self.targets[self.chosen].0
    }

    pub(crate) fn kind(&self) -> PieceKind {
        self.targets[self.chosen].1
    }

    pub(crate) fn offers(&self) -> Vec<Offer> {
        offers(self.kind())
    }

    pub(crate) fn format(&self) -> Exported {
        self.format
    }

    pub(crate) fn meshes(&self) -> bool {
        self.meshes
    }

    pub(crate) fn is_asking(&self) -> bool {
        self.asking
    }

    fn fitting(&self, kind: PieceKind) -> Exported {
        let offers = offers(kind);
        match offers
            .iter()
            .any(|offer| offer.format == self.format && offer.held.is_ok())
        {
            true => self.format,
            false => offers
                .iter()
                .find(|offer| offer.held.is_ok())
                .map_or(Exported::Rikka, |offer| offer.format),
        }
    }
}

#[derive(Debug)]
pub(crate) struct Written {
    pub(crate) path: PathBuf,
    pub(crate) warnings: Vec<String>,
}

impl Animator {
    pub(crate) fn motion_exporting(&self) -> Option<&MotionExporting> {
        self.motion_export.as_ref()
    }

    pub(crate) fn exportable_subjects(&self) -> Vec<Subject> {
        self.cast
            .subjects()
            .into_iter()
            .filter(|subject| {
                self.motion_of(*subject)
                    .is_some_and(|motion| !motion.is_empty())
            })
            .collect()
    }

    pub(crate) fn exportable_targets(&self) -> Vec<Target> {
        let subjects = self.exportable_subjects();
        let scene = (!subjects.is_empty()).then_some(Target::Scene);
        subjects
            .into_iter()
            .map(Target::Subject)
            .chain(scene)
            .collect()
    }

    pub(crate) fn can_export_motion(&self) -> bool {
        !self.exportable_subjects().is_empty()
    }

    pub(crate) fn piece_kind(&self, target: Target) -> Option<PieceKind> {
        let subject = match target {
            Target::Scene => return Some(PieceKind::Scene),
            Target::Subject(subject) => subject,
        };
        Some(match subject {
            Subject::Figure(id) => {
                let figure = self.cast.figure(id)?;
                PieceKind::Figure {
                    humanoid: figure.body.is_some(),
                    pmx: figure.model.extensions.contains::<Pmx>(),
                }
            }
            Subject::Stage | Subject::Accessory(_) => {
                let model = &self.cast.prop(subject)?.prop.model;
                PieceKind::Prop {
                    humanoid: is_humanoid(model),
                    pmx: model.extensions.contains::<Pmx>(),
                }
            }
            Subject::Camera => PieceKind::Camera,
            Subject::Look => PieceKind::Look,
            Subject::Emitter(_) => PieceKind::Emitter,
            Subject::Wind => PieceKind::Wind,
            Subject::Sound(_) => PieceKind::Sound,
        })
    }

    pub(crate) fn subject_label(&self, subject: Subject) -> Label {
        let cast = &self.cast;
        match subject {
            Subject::Figure(id) => cast
                .figure(id)
                .map_or_else(Label::default, |figure| Label::from(figure.name.as_str())),
            Subject::Emitter(id) => cast
                .emitter(id)
                .map_or_else(Label::default, |emitter| Label::from(emitter.name.as_str())),
            Subject::Camera => tr!("animator.subject.camera"),
            Subject::Look => tr!("animator.subject.look"),
            Subject::Wind => tr!("animator.subject.wind"),
            Subject::Stage | Subject::Accessory(_) => {
                cast.prop(subject).map_or_else(Label::default, |track| {
                    wording::prop_subject(track.prop.kind, &track.prop.name)
                })
            }
            Subject::Sound(id) => cast
                .sound_track(id)
                .map_or_else(Label::default, |track| Label::from(track.name())),
        }
    }

    pub(crate) fn target_label(&self, target: Target) -> Label {
        match target {
            Target::Subject(subject) => self.subject_label(subject),
            Target::Scene => tr!("animator.motion_export.scene"),
        }
    }

    pub(crate) fn open_motion_export(&mut self) {
        let targets: Vec<(Target, PieceKind)> = self
            .exportable_targets()
            .into_iter()
            .filter_map(|target| Some((target, self.piece_kind(target)?)))
            .collect();
        if targets.is_empty() {
            return;
        }
        if self.transport.is_playing() {
            self.transport.pause();
        }
        let chosen = self
            .subject
            .and_then(|subject| {
                targets
                    .iter()
                    .position(|(held, _)| *held == Target::Subject(subject))
            })
            .unwrap_or(0);
        let mut exporting = MotionExporting {
            targets,
            chosen,
            format: Exported::Rikka,
            meshes: false,
            asking: false,
        };
        exporting.format = exporting.fitting(exporting.kind());
        self.motion_export = Some(exporting);
    }

    pub(crate) fn close_motion_export(&mut self) {
        self.motion_export = None;
    }

    pub(crate) fn choose_motion_target(&mut self, chosen: usize) {
        let Some(exporting) = &mut self.motion_export else {
            return;
        };
        let Some((_, kind)) = exporting.targets.get(chosen).copied() else {
            return;
        };
        motion::reshape();
        exporting.chosen = chosen;
        exporting.format = exporting.fitting(kind);
    }

    pub(crate) fn choose_motion_format(&mut self, format: Exported) {
        let Some(exporting) = &mut self.motion_export else {
            return;
        };
        if format.holds(exporting.kind()).is_err() || exporting.format == format {
            return;
        }
        motion::reshape();
        exporting.format = format;
    }

    pub(crate) fn set_motion_meshes(&mut self, meshes: bool) {
        if let Some(exporting) = &mut self.motion_export {
            exporting.meshes = meshes;
        }
    }

    pub(crate) fn export_motion(&mut self) {
        let Some(exporting) = self.motion_export.as_mut().filter(|draft| !draft.asking) else {
            return;
        };
        exporting.asking = true;
        let (target, format, meshes) = (exporting.target(), exporting.format, exporting.meshes);
        let name = match target {
            Target::Scene => self.scene_name(),
            Target::Subject(subject) => self.subject_label(subject).to_string(),
        };
        let chooser = Chooser::save(tr!("animator.motion_export.choose").to_string())
            .parent(window_identifier())
            .accept_label(tr!("animator.motion_export.accept").to_string())
            .current_name(format!("{name}.{}", format.extension()))
            .filter(format.filter());
        let chooser = match &self.folder {
            Some(folder) => chooser.current_folder(folder),
            None => chooser,
        };
        spawn_blocking(
            move || chooser.run(),
            move |animator: &mut Animator, chosen: rikka_dialog::Result<ChooserResponse>| {
                if let Some(exporting) = &mut animator.motion_export {
                    exporting.asking = false;
                }
                match chosen {
                    Ok(ChooserResponse::Files(paths)) => match paths.into_iter().next() {
                        Some(path) => {
                            animator.motion_export = None;
                            animator.write_motion(
                                target,
                                format,
                                meshes,
                                path,
                                |animator, written| {
                                    animator.on_motion_written(written);
                                },
                            );
                        }
                        None => skip_view(),
                    },
                    Ok(ChooserResponse::Cancelled) => {}
                    Err(error) => animator.notice = Some(Label::from(error.to_string())),
                }
            },
        );
    }

    fn on_motion_written(&mut self, written: Result<Written, ServeError>) {
        match written {
            Ok(Written { path, warnings }) => {
                self.folder = path.parent().map(Path::to_path_buf);
                match warnings.is_empty() {
                    true => skip_view(),
                    false => {
                        self.notice = Some(tr!(
                            "animator.motion_export.warned",
                            file = wording::file_name(&path).as_str(),
                            warnings = warnings.join("\n").as_str()
                        ));
                    }
                }
            }
            Err(error) => {
                self.notice = Some(tr!(
                    "animator.motion_export.failed",
                    reason = animator_ui::error_chain(&error).as_str()
                ));
            }
        }
    }

    pub(super) fn write_motion(
        &mut self,
        target: Target,
        format: Exported,
        meshes: bool,
        path: PathBuf,
        done: impl FnOnce(&mut Animator, Result<Written, ServeError>) + Send + 'static,
    ) {
        let done: Done = Box::new(done);
        let path = rikka_fs::with_extension(&path, format.extension());
        let job = match (format, target) {
            (Exported::Rikka, Target::Subject(subject)) => self
                .motion_of(subject)
                .filter(|motion| !motion.is_empty())
                .map(|motion| Job::Rikka(motion.document())),
            (Exported::Rikka, Target::Scene) => None,
            (Exported::Model(format), target) => self
                .piece(target)
                .map(|piece| Job::Model(Box::new(piece), format)),
        };
        let Some(job) = job else {
            done(self, Err(ServeError::NothingToExport));
            return;
        };
        spawn_blocking(
            move || (job.run(&path, Options { meshes }), done),
            |animator: &mut Animator, (written, done): (Result<Written, ServeError>, Done)| {
                done(animator, written);
            },
        );
    }

    fn piece(&self, target: Target) -> Option<Piece> {
        let subject = match target {
            Target::Scene => return Some(Piece::Scene(Box::new(self.scene_source()))),
            Target::Subject(subject) => subject,
        };
        Some(match subject {
            Subject::Figure(id) => Piece::Figure {
                figure: Box::new(FigureSource::of(self.cast.figure(id)?)),
                figures: self.figure_sources(),
            },
            Subject::Camera => Piece::Camera {
                camera: self.camera_motion()?,
                figures: self.figure_sources(),
            },
            Subject::Stage | Subject::Accessory(_) => Piece::Prop {
                prop: Box::new(PropSource::of(self.cast.prop(subject)?)),
                figures: self.figure_sources(),
            },
            Subject::Look => Piece::Look {
                look: Box::new(self.look_source()),
                figures: self.figure_sources(),
            },
            Subject::Emitter(id) => Piece::Emitter {
                emitter: EmitterSource {
                    emitter: Arc::clone(self.cast.emitter(id)?),
                    gravity: self.pouring.settings.gravity.vector(),
                },
                figures: self.figure_sources(),
            },
            Subject::Wind => Piece::Wind(Arc::clone(&self.cast.wind().motion)),
            Subject::Sound(_) => return None,
        })
    }

    fn figure_sources(&self) -> Vec<FigureSource> {
        self.cast.figures().iter().map(FigureSource::of).collect()
    }

    fn look_source(&self) -> LookSource {
        let focus = match self.subject {
            Some(Subject::Figure(id)) => self.cast.figure(id).map(|figure| figure.name.clone()),
            _ => None,
        };
        LookSource {
            look: Arc::clone(self.look()),
            camera: self.camera_motion(),
            eye: self.stage.lock().current_eye(),
            focus,
        }
    }

    fn scene_source(&self) -> SceneSource {
        let gravity = self.pouring.settings.gravity.vector();
        SceneSource {
            name: self.scene_name(),
            figures: self.figure_sources(),
            camera: self.camera_motion(),
            props: self.cast.props().map(PropSource::of).collect(),
            look: self.look_source(),
            emitters: self
                .cast
                .emitters()
                .iter()
                .map(|track| EmitterSource {
                    emitter: Arc::clone(&track.motion),
                    gravity,
                })
                .collect(),
            wind: Arc::clone(&self.cast.wind().motion),
            last_frame: self.transport.last_frame(),
        }
    }
}

type Done = Box<dyn FnOnce(&mut Animator, Result<Written, ServeError>) + Send>;

enum Job {
    Rikka(Motion),
    Model(Box<Piece>, MotionFormat),
}

impl Job {
    fn run(self, path: &Path, options: Options) -> Result<Written, ServeError> {
        match self {
            Self::Rikka(motion) => {
                write_rikka(&motion, path)?;
                Ok(Written {
                    path: path.to_path_buf(),
                    warnings: Vec::new(),
                })
            }
            Self::Model(piece, format) => {
                let exported = export(&piece, format, options, path)?;
                Ok(Written {
                    path: exported.path,
                    warnings: exported.warnings.iter().map(ToString::to_string).collect(),
                })
            }
        }
    }
}

fn write_rikka(motion: &Motion, path: &Path) -> Result<(), ServeError> {
    let folder = path.parent().unwrap_or(Path::new(""));
    match motion {
        Motion::Look(look) => {
            let mut portable = (**look).clone();
            portable.map_assets(shared_library(), |asset| {
                match Path::new(asset).strip_prefix(folder) {
                    Ok(inside) => inside.to_string_lossy().into_owned(),
                    Err(_) => asset.to_owned(),
                }
            })?;
            Motion::Look(Box::new(portable)).save(path)?;
        }
        _ => motion.save(path)?,
    }
    Ok(())
}
