use std::path::PathBuf;
use std::sync::Arc;

use animator_cast::{Resolution, Subject};
use animator_export::{Export, ExportError, Job, Report, Reporter, Request, Soundtrack, Target};
use rikka_app::prelude::*;
use rikka_dialog::{Chooser, ChooserResponse, Filter};

use crate::animator::Animator;
use crate::animator::edit::{Edit, Pair};

impl Animator {
    pub(crate) fn apply_sizing(&mut self) {
        if let Some(resolution) = self.output.take_sized() {
            self.resize_output(resolution);
        }
    }

    pub(super) fn resize_output(&mut self, resolution: Resolution) {
        let pair = Pair::new(self.output.resolution(), resolution);
        if pair.is_empty() {
            return;
        }
        self.output.resize(resolution);
        self.record(Subject::Camera, Edit::Output(pair));
    }

    pub(crate) fn can_export(&self) -> bool {
        (!self.cast.figures().is_empty() || !self.cast.sound().is_empty()) && self.job.is_none()
    }

    pub(crate) fn job(&self) -> Option<&Job> {
        self.job.as_ref()
    }

    pub(crate) fn open_export(&mut self) {
        if self.transport.is_playing() {
            self.transport.pause();
        }
        self.output.start_exporting(
            self.transport.last_frame(),
            !self.cast.figures().is_empty(),
            !self.cast.sound().is_empty(),
        );
    }

    pub(crate) fn export(&mut self) {
        let Some(exporting) = self.output.exporting_mut() else {
            return;
        };
        if exporting.is_asking() {
            return;
        }
        let Some(export) = exporting.export() else {
            return;
        };
        exporting.ask(true);
        let encoding = export.encoding;
        let extension = encoding.extension();
        let (title, format) = match encoding.target {
            Target::Video => (
                tr!("animator.export.choose"),
                animator_export::container_label(encoding.container),
            ),
            Target::Audio => (
                tr!("animator.export.choose_sound"),
                animator_export::sound_format_label(encoding.sound_format),
            ),
        };
        let chooser = Chooser::save(title.to_string())
            .parent(window_identifier())
            .accept_label(tr!("animator.export.accept").to_string())
            .current_name(format!("{}.{extension}", self.film_name()))
            .filter(Filter::named(format.to_string()).mime_type(encoding.mime_type()));
        let chooser = match &self.folder {
            Some(folder) => chooser.current_folder(folder),
            None => chooser,
        };
        spawn_blocking(
            move || chooser.run(),
            move |animator: &mut Animator, chosen: rikka_dialog::Result<ChooserResponse>| {
                if let Some(exporting) = animator.output.exporting_mut() {
                    exporting.ask(false);
                }
                match chosen {
                    Ok(ChooserResponse::Files(paths)) => match paths.into_iter().next() {
                        Some(path) => {
                            animator
                                .begin_export(export, rikka_fs::with_extension(&path, extension));
                        }
                        None => skip_view(),
                    },
                    Ok(ChooserResponse::Cancelled) => {}
                    Err(error) => animator.notice = Some(Label::from(error.to_string())),
                }
            },
        );
    }

    fn film_name(&self) -> String {
        self.cast.figures().first().map_or_else(
            || tr!("animator.title").to_string(),
            |figure| figure.name.clone(),
        )
    }

    fn begin_export(&mut self, export: Export, path: PathBuf) {
        let Some(projection) = self
            .output
            .exporting()
            .map(|exporting| exporting.projection())
        else {
            return;
        };
        if self.job.is_some() {
            return;
        }
        self.output.settle(&export, projection);
        if let Err(error) = self.start_job(export, path) {
            self.notice = Some(Label::from(animator_ui::error_chain(&error)));
        }
    }

    pub(super) fn start_job(&mut self, export: Export, path: PathBuf) -> Result<(), ExportError> {
        self.folder = path.parent().map(PathBuf::from);
        let arrangement = self.transport.arrangement();
        let sound = match arrangement.is_empty() {
            true => None,
            false => self
                .transport
                .media()
                .map(|media| Soundtrack { arrangement, media }),
        };
        let request = Request {
            export,
            sound,
            path,
        };
        let sender = self.sender.clone();
        let reporter: Reporter = Arc::new(move |report: Report| {
            let _ = sender.send(move |animator: &mut Animator| animator.on_export_report(report));
        });
        self.job = Some(Job::start(request, reporter)?);
        self.stage_export();
        Ok(())
    }

    pub(super) fn stage_export(&mut self) {
        let surveying = self
            .cast
            .figures()
            .iter()
            .any(|figure| figure.cloth.is_analyzing());
        if surveying || !self.job.as_ref().is_some_and(Job::awaits_stage) {
            return;
        }
        self.show_refined();
        if let Some(job) = &mut self.job {
            job.stage(animator_stage::replica(&self.stage, &self.render));
        }
    }

    pub(crate) fn on_export_report(&mut self, report: Report) {
        match report {
            Report::Cancelled => self.job = None,
            report => match &mut self.job {
                Some(job) => job.apply_report(report),
                None => skip_view(),
            },
        }
        self.tell_exporter();
    }

    pub(crate) fn cancel_export(&mut self) {
        if let Some(job) = &mut self.job {
            job.cancel();
        }
    }

    pub(crate) fn close_export(&mut self) {
        if self.job.as_ref().is_some_and(Job::is_over) {
            self.job = None;
        }
    }

    pub(crate) fn play_export(&mut self) {
        let Some(job) = &self.job else {
            return;
        };
        let opened = rikka_open::open(&rikka_open::path_to_uri(job.path()));
        self.settle_opened(opened);
    }

    pub(crate) fn show_export(&mut self) {
        let Some(job) = &self.job else {
            return;
        };
        let revealed = rikka_open::reveal(job.path());
        self.settle_opened(revealed);
    }

    fn settle_opened(&mut self, opened: rikka_open::Result<()>) {
        match opened {
            Ok(()) => self.close_export(),
            Err(error) => self.notice = Some(Label::from(error.to_string())),
        }
    }
}
