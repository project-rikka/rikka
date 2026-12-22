use std::path::{Path, PathBuf};

use rikka_app::prelude::*;
use rikka_dialog::{Chooser, ChooserResponse, Filter};
use rikka_dirs::{UserDir, UserDirs};
use rikka_image_edit::Imaging;
use rikka_tool::Advance;
use rikka_ui::ComputedImage;
use video_editor_export::{Job, Order, Phase, Range, Report, Settings, Target};

use super::VideoEditor;
use super::serving;
use super::sheet::{Sheet, draft, draft_mut};
use crate::export::{Exporting, Opening};

impl VideoEditor {
    pub(crate) fn exporting(&self) -> Option<&Exporting> {
        draft(&self.sheet)
    }

    pub(crate) fn job(&self) -> Option<&Job> {
        self.job.as_ref()
    }

    pub(crate) fn export_preview(&self) -> Option<ImageSource> {
        self.export_preview.size()?;
        Some(ImageSource::Computed(self.export_preview.clone()))
    }

    pub(crate) fn is_modal(&self) -> bool {
        self.is_asking() || self.sheet.is_some() || self.job.is_some()
    }

    pub(crate) fn can_export(&self) -> bool {
        !self.project().is_empty() && !self.is_modal()
    }

    pub(crate) fn open_export(&mut self, target: Option<Target>) {
        if !self.can_export() {
            return;
        }
        self.commit_marker();
        self.commit_text();
        self.pause();
        let mut settings = self.preferences.export();
        if let Some(target) = target {
            settings.target = target;
        }
        self.export_sheets += 1;
        let project = self.project();
        self.sheet = Some(Sheet::Export(Box::new(Exporting::new(Opening {
            settings,
            range: Range::suggested(project),
            folder: self.export_folder(),
            stem: self.name(),
            frame: self.transport.frame(),
            key: self.export_sheets,
        }))));
    }

    pub(super) fn export_folder(&self) -> PathBuf {
        let projects = self
            .document
            .path()
            .and_then(Path::parent)
            .map(Path::to_path_buf);
        let dirs = UserDirs::load();
        self.preferences
            .export_folder()
            .into_iter()
            .chain(projects)
            .chain(dirs.path(UserDir::Videos))
            .find(|folder| folder.is_dir())
            .or_else(|| dirs.home().map(Path::to_path_buf))
            .unwrap_or_else(std::env::temp_dir)
    }

    pub(crate) fn tune_export(&mut self, change: impl FnOnce(&mut Settings)) {
        if let Some(exporting) = draft_mut::<Exporting>(&mut self.sheet) {
            motion::reshape();
            exporting.tune(change);
        }
    }

    pub(crate) fn select_export_range(&mut self, range: Range) {
        if let Some(exporting) = draft_mut::<Exporting>(&mut self.sheet) {
            exporting.select_range(range);
        }
    }

    pub(crate) fn toggle_export_details(&mut self) {
        if let Some(exporting) = draft_mut::<Exporting>(&mut self.sheet) {
            exporting.toggle_details();
        }
    }

    pub(crate) fn close_export_sheet(&mut self) {
        self.sheet = None;
    }

    pub(crate) fn select_export_location(&mut self) {
        let Some(exporting) = draft_mut::<Exporting>(&mut self.sheet) else {
            return;
        };
        if exporting.is_asking() {
            return;
        }
        exporting.ask(true);
        let settings = exporting.settings();
        let named = exporting
            .path()
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        let chooser = Chooser::save(tr!("video-editor.export.choose").to_string())
            .parent(window_identifier())
            .accept_label(tr!("video-editor.export.accept").to_string())
            .current_name(named)
            .filter(
                Filter::named(settings.extension().to_uppercase()).mime_type(settings.mime_type()),
            )
            .current_folder(exporting.folder());
        spawn_blocking(
            move || chooser.run(),
            |editor: &mut VideoEditor, selected: rikka_dialog::Result<ChooserResponse>| {
                let Some(exporting) = draft_mut::<Exporting>(&mut editor.sheet) else {
                    return;
                };
                exporting.ask(false);
                match selected {
                    Ok(ChooserResponse::Files(paths)) => {
                        if let Some(path) = paths.into_iter().next() {
                            exporting.selected(path);
                        }
                    }
                    Ok(ChooserResponse::Cancelled) => {}
                    Err(trouble) => exporting.fail(tr!(
                        "video-editor.export.unasked",
                        reason = &trouble.to_string()
                    )),
                }
            },
        );
    }

    pub(crate) fn export(&mut self) {
        let Some(exporting) = draft_mut::<Exporting>(&mut self.sheet) else {
            return;
        };
        if exporting.is_asking() || self.job.is_some() {
            return;
        }
        let Some(order) = exporting.order(self.document.project()) else {
            return;
        };
        let settings = *exporting.settings();
        let folder = exporting.folder().to_path_buf();
        match self.start_export(order) {
            Ok(()) => {
                self.preferences.keep_export(&settings);
                self.preferences.keep_export_folder(&folder);
            }
            Err(trouble) => {
                if let Some(exporting) = draft_mut::<Exporting>(&mut self.sheet) {
                    exporting.fail(trouble);
                }
            }
        }
    }

    pub(super) fn start_export(&mut self, order: Order) -> Result<(), Label> {
        let Some(compute) = rikka_picture::SharedGpu::published_compute() else {
            return Err(tr!("video-editor.export.no_gpu"));
        };
        let imaging = Imaging::shared(&compute);
        let preview = ComputedImage::default();
        let preview_frame = preview.clone();
        let sender = self.sender.clone();
        let job = Job::start(order, imaging, move |report| match report {
            Report::Previewed(frame) => preview_frame.show(frame),
            report => {
                let _ = sender.send(move |editor: &mut VideoEditor| editor.hear_export(report));
            }
        })
        .map_err(|trouble| {
            tr!(
                "video-editor.export.unstarted",
                reason = &trouble.to_string()
            )
        })?;
        self.export_preview = preview;
        self.sheet = None;
        self.job = Some(job);
        Ok(())
    }

    pub(crate) fn hear_export(&mut self, report: Report) {
        let Some(job) = &mut self.job else {
            skip_view();
            return;
        };
        job.hear(report);
        let phase = job.phase();
        let settled = match phase {
            Phase::Done(summary) => Some(Ok(serving::exported(summary))),
            Phase::Failed(error) => Some(Err(format!("The export failed: {error}"))),
            Phase::Cancelled => Some(Err("The person cancelled the export.".to_owned())),
            Phase::Preparing | Phase::Rendering | Phase::Finishing | Phase::Cancelling => None,
        };
        let advance = Advance::new(job.done() as f64, job.total() as f64);
        for answer in &self.export_waiters {
            answer.progress().report(advance.clone());
        }
        let cancelled = matches!(phase, Phase::Cancelled);
        if let Some(result) = settled {
            for answer in self.export_waiters.drain(..) {
                serving::reply(answer, result.clone());
            }
        }
        if cancelled {
            self.drop_export();
        }
    }

    pub(crate) fn cancel_export(&mut self) {
        if let Some(job) = &mut self.job {
            job.cancel();
        }
    }

    pub(crate) fn close_export(&mut self) {
        if self.job.as_ref().is_some_and(Job::is_over) {
            self.drop_export();
        }
    }

    fn drop_export(&mut self) {
        self.job = None;
        self.export_preview = ComputedImage::default();
    }

    fn exported(&self) -> Option<&Path> {
        match self.job.as_ref()?.phase() {
            Phase::Done(summary) => Some(&summary.path),
            _ => None,
        }
    }

    pub(crate) fn show_export(&mut self) {
        let Some(path) = self.exported() else {
            return;
        };
        let revealed = rikka_open::reveal(path);
        self.settle_opened(revealed);
    }

    pub(crate) fn open_export_result(&mut self) {
        let Some(path) = self.exported() else {
            return;
        };
        let opened = rikka_open::open(&rikka_open::path_to_uri(path));
        self.settle_opened(opened);
    }

    fn settle_opened(&mut self, opened: rikka_open::Result<()>) {
        match opened {
            Ok(()) => self.close_export(),
            Err(trouble) => {
                self.notice = Some(tr!(
                    "video-editor.export.unopened",
                    reason = &trouble.to_string()
                ));
            }
        }
    }
}
