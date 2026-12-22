use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rikka_app::prelude::*;
use rikka_dialog::{Chooser, ChooserResponse, Filter};
use rikka_tool::Reply;
use video_editor_project::{Document, EXTENSION, MediaId, Project};

use super::VideoEditor;
use super::serving::{self, Answer};
use super::session::Session;
use super::writing::Draft;

type Written = (video_editor_project::Result<()>, Option<Answer>);
type Opened = (video_editor_project::Result<Document>, Option<Answer>);

#[derive(Clone, Debug, PartialEq, Eq)]
enum PendingAction {
    Close,
    StartOver,
    Open(Option<PathBuf>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct UnsavedPrompt {
    action: PendingAction,
    saving: bool,
}

impl UnsavedPrompt {
    pub(crate) fn is_saving(&self) -> bool {
        self.saving
    }
}

fn projects() -> Filter {
    Filter::named(tr!("video-editor.file.projects").to_string()).pattern(format!("*.{EXTENSION}"))
}

pub(crate) fn is_project(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case(EXTENSION))
}

impl VideoEditor {
    pub(crate) fn name(&self) -> String {
        match self.document.path().and_then(Path::file_stem) {
            Some(stem) => stem.to_string_lossy().into_owned(),
            None => tr!("video-editor.untitled").to_string(),
        }
    }

    pub(crate) fn is_modified(&self) -> bool {
        self.document.is_modified() || self.session.writing.as_ref().is_some_and(Draft::is_dirty)
    }

    pub(crate) fn unsaved_prompt(&self) -> Option<&UnsavedPrompt> {
        self.unsaved_prompt.as_ref()
    }

    pub(crate) fn is_asking(&self) -> bool {
        self.unsaved_prompt.is_some()
    }

    fn confirm_unsaved(&mut self, action: PendingAction) {
        if self.unsaved_prompt.is_some() {
            return;
        }
        match self.is_modified() {
            true => {
                self.pause();
                self.unsaved_prompt = Some(UnsavedPrompt {
                    action,
                    saving: false,
                });
            }
            false => self.perform(action),
        }
    }

    pub(crate) fn ask_to_close(&mut self) {
        self.close_export_sheet();
        self.confirm_unsaved(PendingAction::Close);
    }

    pub(crate) fn ask_to_start_over(&mut self) {
        self.confirm_unsaved(PendingAction::StartOver);
    }

    pub(crate) fn ask_to_open(&mut self) {
        self.confirm_unsaved(PendingAction::Open(None));
    }

    pub(crate) fn ask_to_open_project(&mut self, path: PathBuf) {
        self.confirm_unsaved(PendingAction::Open(Some(path)));
    }
    pub(crate) fn answer(&mut self, answer: Unsaved) {
        let Some(unsaved_prompt) = self.unsaved_prompt.clone() else {
            return;
        };
        match answer {
            Unsaved::Cancel => self.unsaved_prompt = None,
            Unsaved::Discard => {
                self.unsaved_prompt = None;
                self.perform(unsaved_prompt.action);
            }
            Unsaved::Save => {
                self.unsaved_prompt = Some(UnsavedPrompt {
                    saving: true,
                    ..unsaved_prompt
                });
                self.save();
            }
        }
    }

    fn perform(&mut self, action: PendingAction) {
        match action {
            PendingAction::Close => request_window(WindowRequest::Close),
            PendingAction::StartOver => self.hold(Document::new()),
            PendingAction::Open(Some(path)) => self.open_project(path, None),
            PendingAction::Open(None) => self.select_project(),
        }
    }

    fn saved_then(&mut self, saved: bool) {
        let Some(unsaved_prompt) = self.unsaved_prompt.take() else {
            return;
        };
        match saved {
            true => self.perform(unsaved_prompt.action),
            false => self.unsaved_prompt = None,
        }
    }

    pub(crate) fn save(&mut self) {
        match self.document.path() {
            Some(path) => {
                let path = path.to_path_buf();
                self.write(path, None);
            }
            None => self.save_as(),
        }
    }

    pub(crate) fn save_as(&mut self) {
        let named = format!("{}.{EXTENSION}", self.name());
        let chooser = Chooser::save(tr!("video-editor.save.title").to_string())
            .parent(window_identifier())
            .accept_label(tr!("video-editor.save.accept").to_string())
            .current_name(named)
            .filter(projects());
        let chooser = match self
            .document
            .path()
            .and_then(Path::parent)
            .or(self.folder.as_deref())
        {
            Some(folder) => chooser.current_folder(folder),
            None => chooser,
        };
        spawn_blocking(
            move || chooser.run(),
            |editor: &mut VideoEditor, selected: rikka_dialog::Result<ChooserResponse>| {
                match selected {
                    Ok(ChooserResponse::Files(paths)) => match paths.into_iter().next() {
                        Some(path) => {
                            editor.write(rikka_fs::with_extension(&path, EXTENSION), None);
                        }
                        None => editor.saved_then(false),
                    },
                    Ok(ChooserResponse::Cancelled) => editor.saved_then(false),
                    Err(trouble) => {
                        editor.notice = Some(tr!(
                            "video-editor.save.unasked",
                            reason = &trouble.to_string()
                        ));
                        editor.saved_then(false);
                    }
                }
            },
        );
    }

    pub(super) fn write(&mut self, path: PathBuf, answer: Option<Answer>) {
        self.commit_marker();
        self.commit_text();
        let project = Arc::clone(self.project());
        let revision = self.document.revision();
        let target = path.clone();
        spawn_blocking(
            move || (video_editor_project::save(&project, &target), answer),
            move |editor: &mut VideoEditor, (result, answer): Written| match result {
                Ok(()) => {
                    editor.folder = path.parent().map(Path::to_path_buf);
                    editor.document.saved(path.clone(), revision);
                    editor.retitle();
                    editor.saved_then(true);
                    if let Some(answer) = answer {
                        serving::reply(
                            answer,
                            Ok(Reply::new(format!("Saved to {}.", path.display()))),
                        );
                    }
                }
                Err(error) => {
                    editor.notice =
                        Some(tr!("video-editor.save.failed", reason = &error.to_string()));
                    editor.saved_then(false);
                    if let Some(answer) = answer {
                        serving::reply(answer, Err(format!("Saving failed: {error}")));
                    }
                }
            },
        );
    }

    fn select_project(&mut self) {
        let chooser = Chooser::open(tr!("video-editor.open.title").to_string())
            .parent(window_identifier())
            .accept_label(tr!("video-editor.open.accept").to_string())
            .filter(projects());
        let chooser = match &self.folder {
            Some(folder) => chooser.current_folder(folder),
            None => chooser,
        };
        spawn_blocking(
            move || chooser.run(),
            |editor: &mut VideoEditor, selected: rikka_dialog::Result<ChooserResponse>| {
                match selected {
                    Ok(ChooserResponse::Files(paths)) => match paths.into_iter().next() {
                        Some(path) => editor.open_project(path, None),
                        None => skip_view(),
                    },
                    Ok(ChooserResponse::Cancelled) => skip_view(),
                    Err(trouble) => {
                        editor.notice = Some(tr!(
                            "video-editor.open.unasked",
                            reason = &trouble.to_string()
                        ));
                    }
                }
            },
        );
    }

    pub(super) fn open_project(&mut self, path: PathBuf, answer: Option<Answer>) {
        spawn_blocking(
            move || (Document::open(path), answer),
            |editor: &mut VideoEditor, (result, answer): Opened| match result {
                Ok(document) => {
                    editor.folder = document
                        .path()
                        .and_then(Path::parent)
                        .map(Path::to_path_buf);
                    editor.hold(document);
                    editor.scale.fit(editor.project().end());
                    if let Some(answer) = answer {
                        editor.note_seen();
                        serving::reply(answer, Ok(editor.opened()));
                    }
                }
                Err(error) => {
                    editor.notice =
                        Some(tr!("video-editor.open.failed", reason = &error.to_string()));
                    if let Some(answer) = answer {
                        serving::reply(answer, Err(format!("Opening failed: {error}")));
                    }
                }
            },
        );
    }

    pub(super) fn hold(&mut self, document: Document) {
        self.end_transition_preview();
        self.pause();
        self.session = Session::default();
        self.sheet = None;
        self.live.settle();
        for path in linked(self.project()).values() {
            self.media_previews.forget(path);
        }
        self.document = document;
        self.offline = Arc::default();
        self.linked = None;
        self.asking_relink = true;
        self.notice = None;
        self.transport.seek(0);
        self.changed();
        self.retitle();
    }

    pub(crate) fn look_for_missing(&mut self) {
        let linked = linked(self.project());
        if self.linked.as_ref() == Some(&linked) {
            return;
        }
        self.linked = Some(linked.clone());
        spawn_blocking(
            move || {
                let missing = missing(&linked);
                (linked, missing)
            },
            |editor: &mut VideoEditor, (linked, missing): (Linked, BTreeSet<MediaId>)| {
                if editor.linked.as_ref() != Some(&linked) {
                    skip_view();
                    return;
                }
                let asking = std::mem::take(&mut editor.asking_relink);
                let mut returned = false;
                for path in editor
                    .offline
                    .iter()
                    .filter(|media| !missing.contains(media))
                    .filter_map(|media| linked.get(media))
                {
                    editor.media_previews.forget(path);
                    returned = true;
                }
                let changed = missing != *editor.offline;
                if changed {
                    editor.offline = Arc::new(missing);
                    editor.watch_offline(&linked);
                }
                if returned {
                    editor.playback.reopen_offline();
                }
                match asking && !editor.offline.is_empty() {
                    true => editor.open_relink(),
                    false if !changed => skip_view(),
                    false => {}
                }
            },
        );
    }

    fn watch_offline(&mut self, linked: &Linked) {
        self.offline_watch = None;
        let paths: Vec<PathBuf> = self
            .offline
            .iter()
            .filter_map(|media| linked.get(media).cloned())
            .collect();
        if paths.is_empty() {
            return;
        }
        let sender = self.sender.clone();
        let watch = rikka_xdg::Watch::paths(paths, move || {
            let _ = sender.send(VideoEditor::recheck_media);
        });
        match watch {
            Ok(watch) => self.offline_watch = Some(watch),
            Err(error) => tracing::warn!(%error, "cannot watch offline media"),
        }
    }

    fn recheck_media(&mut self) {
        self.linked = None;
        self.look_for_missing();
        skip_view();
    }
}

pub(crate) type Linked = BTreeMap<MediaId, PathBuf>;

fn linked(project: &Project) -> Linked {
    let used: BTreeSet<MediaId> = project
        .clips()
        .filter_map(|(_, clip)| clip.media())
        .collect();
    used.into_iter()
        .filter_map(|media| Some((media, project.media(media)?.path().to_path_buf())))
        .collect()
}

fn missing(linked: &Linked) -> BTreeSet<MediaId> {
    linked
        .iter()
        .filter(|(_, path)| !path.is_file())
        .map(|(media, _)| *media)
        .collect()
}
