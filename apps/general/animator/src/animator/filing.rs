use std::path::{Path, PathBuf};
use std::time::Duration;

use animator_document::{Collect, Reference, Scene};
use rikka_app::prelude::*;
use rikka_dialog::{Chooser, ChooserResponse, Filter};
use rikka_tool::Reply;

use crate::animator::Animator;
use crate::animator::recovery::{self, Recovery, Stale};
use crate::animator::relinking::Relinking;
use crate::animator::scene::Mark;
use crate::animator::serving::{Answer, ServeError};
use crate::opening::{self, Staged};

const AUTOSAVING: &str = "animator.autosave";
const AUTOSAVE: Duration = Duration::from_secs(120);

#[derive(Debug, Default)]
pub(crate) struct Filing {
    pub(super) path: Option<PathBuf>,
    pub(super) saved: Option<Mark>,
    autosaved: Option<Mark>,
    prompt: Option<UnsavedPrompt>,
    pub(super) sheet: Option<FileSheet>,
    opening: bool,
    recovery: Option<Recovery>,
}

#[derive(Debug)]
pub(crate) enum FileSheet {
    Relink(Box<Relinking>),
    Recover(Stale),
}

#[derive(Debug)]
pub(crate) struct Opening {
    read_from: PathBuf,
    document: Option<PathBuf>,
    clean: bool,
    then: Vec<PathBuf>,
    recovered: Option<Stale>,
    answer: Option<Answer>,
}

impl Opening {
    fn file(path: PathBuf) -> Self {
        Self {
            document: Some(path.clone()),
            read_from: path,
            clean: true,
            then: Vec::new(),
            recovered: None,
            answer: None,
        }
    }

    fn recovered(stale: Stale) -> Self {
        Self {
            read_from: stale.scene().to_path_buf(),
            document: stale.origin().map(Path::to_path_buf),
            clean: false,
            then: Vec::new(),
            recovered: Some(stale),
            answer: None,
        }
    }

    pub(crate) fn document(&self) -> Option<&Path> {
        self.document.as_deref()
    }

    fn fail(self, error: ServeError) -> Label {
        let label = Label::from(animator_ui::error_chain(&error));
        if let Some(answer) = self.answer {
            answer.send(Err(error));
        }
        label
    }
}

#[derive(Debug)]
enum Pending {
    Close,
    New,
    Open {
        path: Option<PathBuf>,
        then: Vec<PathBuf>,
    },
    Restore(Stale),
}

#[derive(Debug)]
pub(crate) struct UnsavedPrompt {
    pending: Pending,
    saving: bool,
}

impl UnsavedPrompt {
    pub(crate) fn is_saving(&self) -> bool {
        self.saving
    }
}

pub(super) enum Saving {
    Quiet,
    Prompt,
    Answer(Answer),
}

fn scenes() -> Filter {
    Filter::named(tr!("animator.scene.files").to_string()).mime_type(Scene::MIME)
}

pub(crate) fn is_scene(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case(Scene::EXTENSION))
}

impl Animator {
    pub(crate) fn scene_name(&self) -> String {
        match self.filing.path.as_deref().and_then(Path::file_stem) {
            Some(stem) => stem.to_string_lossy().into_owned(),
            None => tr!("animator.scene.untitled").to_string(),
        }
    }

    pub(crate) fn scene_path(&self) -> Option<&Path> {
        self.filing.path.as_deref()
    }

    pub(crate) fn is_modified(&self) -> bool {
        self.filing.saved.as_ref() != Some(&self.mark())
    }

    pub(crate) fn unsaved_prompt(&self) -> Option<&UnsavedPrompt> {
        self.filing.prompt.as_ref()
    }

    pub(crate) fn recovering(&self) -> Option<&Stale> {
        match self.filing.sheet.as_ref()? {
            FileSheet::Recover(stale) => Some(stale),
            FileSheet::Relink(_) => None,
        }
    }

    pub(crate) fn is_opening(&self) -> bool {
        self.filing.opening
    }

    pub(crate) fn can_file(&self) -> bool {
        !self.loading.busy && !self.filing.opening && self.job.is_none()
    }

    pub(super) fn start_filing(&mut self) {
        self.filing.saved = Some(self.mark());
        match Recovery::claim() {
            Ok(recovery) => self.filing.recovery = Some(recovery),
            Err(error) => tracing::warn!(%error, "cannot keep a recovery file"),
        }
        if !rikka_assist::is_hosted() {
            self.look_for_recovery();
        }
        every_keyed(AUTOSAVING, AUTOSAVE, |animator: &mut Animator| {
            animator.autosave()
        });
    }

    fn look_for_recovery(&self) {
        spawn_blocking(
            recovery::find_stale,
            |animator: &mut Animator, stale| match stale {
                Ok(Some(stale)) if animator.filing.sheet.is_none() => {
                    animator.filing.sheet = Some(FileSheet::Recover(stale));
                }
                Ok(Some(stale)) => drop(stale),
                Ok(None) => skip_view(),
                Err(error) => {
                    tracing::warn!(%error, "cannot look for recovery files");
                    skip_view();
                }
            },
        );
    }

    fn autosave(&mut self) {
        skip_view();
        let mark = self.mark();
        if self.filing.opening
            || self.filing.saved.as_ref() == Some(&mark)
            || self.filing.autosaved.as_ref() == Some(&mark)
        {
            return;
        }
        let Some(recovery) = &self.filing.recovery else {
            return;
        };
        let path = recovery.scene().to_path_buf();
        let scene = self.scene();
        spawn_blocking(
            move || (scene.save(&path), mark),
            |animator: &mut Animator, (saved, mark): (animator_document::Result<()>, Mark)| {
                skip_view();
                match saved {
                    Ok(()) if animator.is_modified() => animator.filing.autosaved = Some(mark),
                    Ok(()) => animator.discard_recovery_file(),
                    Err(error) => tracing::warn!(%error, "cannot write the recovery file"),
                }
            },
        );
    }

    fn discard_recovery_file(&mut self) {
        self.filing.autosaved = None;
        if let Some(recovery) = &self.filing.recovery {
            recovery.discard();
        }
    }

    fn note_document(&mut self, path: Option<PathBuf>) {
        if let Some(folder) = path.as_deref().and_then(Path::parent) {
            self.folder = Some(folder.to_path_buf());
        }
        if let Some(recovery) = &mut self.filing.recovery
            && let Err(error) = recovery.note_origin(path.as_deref())
        {
            tracing::warn!(%error, "cannot note the scene beside its recovery file");
        }
        self.filing.path = path;
    }

    fn confirm(&mut self, pending: Pending) {
        if self.filing.prompt.is_some() {
            return;
        }
        match self.is_modified() {
            true => {
                if self.transport.is_playing() {
                    self.transport.pause();
                }
                self.filing.prompt = Some(UnsavedPrompt {
                    pending,
                    saving: false,
                });
            }
            false => self.carry_out(pending),
        }
    }

    pub(crate) fn ask_to_close(&mut self) {
        self.output.close();
        self.motion_export = None;
        self.confirm(Pending::Close);
    }

    pub(crate) fn ask_for_new_scene(&mut self) {
        if self.can_file() {
            self.confirm(Pending::New);
        }
    }

    pub(crate) fn ask_to_open_scene(&mut self) {
        if self.can_file() {
            self.confirm(Pending::Open {
                path: None,
                then: Vec::new(),
            });
        }
    }

    pub(crate) fn ask_to_open_scene_file(&mut self, path: PathBuf, then: Vec<PathBuf>) {
        match self.can_file() {
            true => self.confirm(Pending::Open {
                path: Some(path),
                then,
            }),
            false => self.notice = Some(tr!("animator.scene.busy")),
        }
    }

    pub(crate) fn answer(&mut self, answer: Unsaved) {
        let Some(prompt) = self.filing.prompt.as_mut() else {
            return;
        };
        match answer {
            Unsaved::Cancel => self.filing.prompt = None,
            Unsaved::Discard => {
                if let Some(prompt) = self.filing.prompt.take() {
                    self.carry_out(prompt.pending);
                }
            }
            Unsaved::Save => {
                prompt.saving = true;
                self.save_scene_then(Saving::Prompt);
            }
        }
    }

    fn carry_out(&mut self, pending: Pending) {
        match pending {
            Pending::Close => request_window(WindowRequest::Close),
            Pending::New => self.new_scene(),
            Pending::Open {
                path: Some(path),
                then,
            } => {
                let mut opening = Opening::file(path);
                opening.then = then;
                self.read_scene(opening);
            }
            Pending::Open { path: None, .. } => self.choose_scene(),
            Pending::Restore(stale) => self.read_scene(Opening::recovered(stale)),
        }
    }

    fn saved_then(&mut self, saved: bool) {
        let Some(prompt) = self.filing.prompt.take() else {
            return;
        };
        match saved {
            true => self.carry_out(prompt.pending),
            false => skip_view(),
        }
    }

    pub(crate) fn save_scene(&mut self) {
        self.save_scene_then(Saving::Quiet);
    }

    fn save_scene_then(&mut self, saving: Saving) {
        match self.filing.path.clone() {
            Some(path) => self.write_scene(path, saving),
            None => self.save_scene_as_then(saving),
        }
    }

    pub(crate) fn save_scene_as(&mut self) {
        self.save_scene_as_then(Saving::Quiet);
    }

    fn save_scene_as_then(&mut self, saving: Saving) {
        let chooser = Chooser::save(tr!("animator.scene.save_title").to_string())
            .parent(window_identifier())
            .accept_label(tr!("animator.scene.save_accept").to_string())
            .current_name(format!("{}.{}", self.scene_name(), Scene::EXTENSION))
            .filter(scenes());
        let near = self
            .filing
            .path
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_path_buf)
            .or_else(|| self.folder.clone());
        let chooser = match near {
            Some(folder) => chooser.current_folder(folder),
            None => chooser,
        };
        spawn_blocking(
            move || (chooser.run(), saving),
            |animator: &mut Animator,
             (chosen, saving): (rikka_dialog::Result<ChooserResponse>, Saving)| {
                match chosen {
                    Ok(ChooserResponse::Files(paths)) => match paths.into_iter().next() {
                        Some(path) => {
                            animator.write_scene(
                                rikka_fs::with_extension(&path, Scene::EXTENSION),
                                saving,
                            );
                        }
                        None => animator.unsaved(saving, None),
                    },
                    Ok(ChooserResponse::Cancelled) => animator.unsaved(saving, None),
                    Err(error) => {
                        let label = tr!(
                            "animator.scene.unasked",
                            reason = error.to_string().as_str()
                        );
                        animator.unsaved(saving, Some(label));
                    }
                }
            },
        );
    }

    pub(super) fn write_scene(&mut self, path: PathBuf, saving: Saving) {
        let scene = self.scene();
        let mark = self.mark();
        spawn_blocking(
            move || (scene.save(&path), path, mark, saving),
            |animator: &mut Animator,
             (written, path, mark, saving): (
                animator_document::Result<()>,
                PathBuf,
                Mark,
                Saving,
            )| match written {
                Ok(()) => {
                    animator.note_document(Some(path.clone()));
                    animator.filing.saved = Some(mark);
                    if !animator.is_modified() {
                        animator.discard_recovery_file();
                    }
                    match saving {
                        Saving::Quiet => {}
                        Saving::Prompt => animator.saved_then(true),
                        Saving::Answer(answer) => {
                            let said = format!("Saved to {}.", path.display());
                            answer.send(Ok(Reply::new(said)));
                        }
                    }
                }
                Err(error) => {
                    let error = ServeError::Document(error);
                    let label = tr!(
                        "animator.scene.save_failed",
                        reason = animator_ui::error_chain(&error).as_str()
                    );
                    match saving {
                        Saving::Answer(answer) => answer.send(Err(error)),
                        saving => animator.unsaved(saving, Some(label)),
                    }
                }
            },
        );
    }

    fn unsaved(&mut self, saving: Saving, notice: Option<Label>) {
        if notice.is_some() {
            self.notice = notice;
        }
        match saving {
            Saving::Quiet => skip_view(),
            Saving::Prompt => self.saved_then(false),
            Saving::Answer(answer) => answer.send(Err(ServeError::Untitled)),
        }
    }

    pub(super) fn new_scene(&mut self) {
        self.motion_export = None;
        self.clear_scene();
        self.adopt_settings(self.fresh_settings());
        self.note_document(None);
        self.refresh();
        self.filing.saved = Some(self.mark());
        self.discard_recovery_file();
    }

    fn choose_scene(&mut self) {
        let chooser = Chooser::open(tr!("animator.scene.open_title").to_string())
            .parent(window_identifier())
            .accept_label(tr!("animator.scene.open_accept").to_string())
            .filter(scenes());
        let chooser = match &self.folder {
            Some(folder) => chooser.current_folder(folder),
            None => chooser,
        };
        spawn_blocking(
            move || chooser.run(),
            |animator: &mut Animator, chosen: rikka_dialog::Result<ChooserResponse>| match chosen {
                Ok(ChooserResponse::Files(paths)) => match paths.into_iter().next() {
                    Some(path) => animator.read_scene(Opening::file(path)),
                    None => skip_view(),
                },
                Ok(ChooserResponse::Cancelled) => skip_view(),
                Err(error) => {
                    animator.notice = Some(tr!(
                        "animator.scene.unasked",
                        reason = error.to_string().as_str()
                    ));
                }
            },
        );
    }

    pub(super) fn open_scene_for_tool(&mut self, path: PathBuf, answer: Answer) {
        let mut opening = Opening::file(path);
        opening.answer = Some(answer);
        self.read_scene(opening);
    }

    fn read_scene(&mut self, opening: Opening) {
        self.filing.opening = true;
        spawn_blocking(
            move || (read(&opening.read_from), opening),
            |animator: &mut Animator, (read, opening): (Read, Opening)| match read {
                Ok((scene, missing)) if missing.is_empty() => animator.stage_scene(scene, opening),
                Ok((scene, missing)) => {
                    animator.filing.opening = false;
                    animator.filing.sheet = Some(FileSheet::Relink(Box::new(Relinking::new(
                        scene, opening, missing,
                    ))));
                }
                Err(error) => {
                    animator.filing.opening = false;
                    let label = opening.fail(ServeError::Document(error));
                    animator.notice = Some(tr!(
                        "animator.scene.open_failed",
                        reason = label.to_string().as_str()
                    ));
                }
            },
        );
    }

    pub(super) fn stage_scene(&mut self, scene: Scene, opening: Opening) {
        self.filing.opening = true;
        let uploads = self.stage.lock().uploads();
        spawn_blocking(
            move || {
                let staged = opening::stage(&scene, uploads.as_ref());
                (scene, staged, opening)
            },
            |animator: &mut Animator, (scene, staged, opening): (Scene, Staged, Opening)| {
                animator.on_scene_staged(scene, staged, opening);
            },
        );
    }

    fn on_scene_staged(&mut self, scene: Scene, staged: Staged, opening: Opening) {
        let Opening {
            document,
            clean,
            then,
            recovered,
            answer,
            ..
        } = opening;
        self.filing.opening = false;
        self.motion_export = None;
        self.install_scene(scene, staged);
        self.note_document(document);
        self.filing.saved = clean.then(|| self.mark());
        self.discard_recovery_file();
        if let Some(stale) = recovered {
            stale.discard();
        }
        if let Some(answer) = answer {
            self.answer_opened(answer);
        }
        self.load(then);
    }

    pub(crate) fn restore_recovery(&mut self) {
        if let Some(FileSheet::Recover(stale)) = self.filing.sheet.take() {
            self.confirm(Pending::Restore(stale));
        }
    }

    pub(crate) fn postpone_recovery(&mut self) {
        if let Some(FileSheet::Recover(stale)) = self.filing.sheet.take() {
            drop(stale);
        }
    }

    pub(crate) fn discard_recovery(&mut self) {
        if let Some(FileSheet::Recover(stale)) = self.filing.sheet.take() {
            spawn_blocking(move || stale.discard(), |_: &mut Animator, ()| skip_view());
        }
    }

    pub(crate) fn collect_scene(&mut self) {
        let chooser = Chooser::open(tr!("animator.collect.title").to_string())
            .parent(window_identifier())
            .accept_label(tr!("animator.collect.accept").to_string())
            .directory(true);
        let chooser = match &self.folder {
            Some(folder) => chooser.current_folder(folder),
            None => chooser,
        };
        let scene = self.scene();
        let name = format!("{}.{}", self.scene_name(), Scene::EXTENSION);
        let document = self.filing.path.clone();
        let companions = self.companions();
        spawn_blocking(
            move || -> Result<Option<PathBuf>, CollectError> {
                let folder = match chooser.run()? {
                    ChooserResponse::Files(paths) => match paths.into_iter().next() {
                        Some(folder) => folder,
                        None => return Ok(None),
                    },
                    ChooserResponse::Cancelled => return Ok(None),
                };
                let collect = companions.into_iter().fold(
                    match document {
                        Some(document) => Collect::new(&folder, name).with_document(document),
                        None => Collect::new(&folder, name),
                    },
                    |collect, (model, beside)| {
                        let present = beside
                            .into_iter()
                            .filter(|companion| {
                                model
                                    .parent()
                                    .is_some_and(|parent| parent.join(companion).is_file())
                            })
                            .collect::<Vec<PathBuf>>();
                        collect.with_companions(model, present)
                    },
                );
                let collection = scene.collected(&collect)?;
                collection.write()?;
                Ok(Some(collection.path().to_path_buf()))
            },
            |animator: &mut Animator, collected: Result<Option<PathBuf>, CollectError>| {
                match collected {
                    Ok(Some(path)) => animator.read_scene(Opening::file(path)),
                    Ok(None) => skip_view(),
                    Err(error) => {
                        animator.notice = Some(Label::from(animator_ui::error_chain(&error)))
                    }
                }
            },
        );
    }

    fn companions(&self) -> Vec<(PathBuf, Vec<PathBuf>)> {
        let figures = self
            .cast
            .figures()
            .iter()
            .filter_map(|figure| Some((figure.cloth.model_file()?, &figure.model)));
        let props = self
            .cast
            .props()
            .filter_map(|track| Some((track.prop.model_file()?, &track.prop.model)));
        figures
            .chain(props)
            .filter(|(file, _)| file.member().is_none())
            .map(|(file, model)| {
                let path = file.path().to_path_buf();
                let beside = model
                    .images
                    .iter()
                    .map(|image| PathBuf::from(&image.name))
                    .filter(|name| name.is_relative())
                    .chain(model.metadata.companions.iter().cloned())
                    .collect();
                (path, beside)
            })
            .collect()
    }
}

type Read = animator_document::Result<(Scene, Vec<Reference>)>;

fn read(path: &Path) -> Read {
    let scene = Scene::load(path)?;
    let missing = scene
        .references()?
        .into_iter()
        .filter(|reference| !reference.path.is_file())
        .collect();
    Ok((scene, missing))
}

#[derive(Debug, thiserror::Error)]
enum CollectError {
    #[error("cannot choose the folder")]
    Dialog(#[from] rikka_dialog::Error),
    #[error("cannot collect the scene")]
    Scene(#[from] animator_document::Error),
}
