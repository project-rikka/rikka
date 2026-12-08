mod view;

use std::path::PathBuf;
use std::sync::Arc;

use files_core::Location;
use files_drives::{Disk, DiskId, DriveKind};
use files_media::{BackupFormat, Disks, Image, Job, Method, Order, Outcome, Status};
use rikka_app::prelude::*;
use rikka_dialog::{Chooser, ChooserResponse, Filter};
use rikka_notify::{Icon, Notification, Notifications};

use crate::devices::{self, Command, Devices};
use crate::services::Services;
use crate::wording;

const INSPECTION: &str = "files-media-inspection";
const UPDATES: &str = "files-media-updates";
const DESKTOP_ENTRY: &str = "rikka-files";
const IMAGE_PATTERNS: &[&str] = &[
    "*.iso",
    "*.img",
    "*.raw",
    "*.iso.xz",
    "*.img.xz",
    "*.raw.xz",
    "*.img.gz",
    "*.raw.gz",
    "*.img.zst",
    "*.raw.zst",
    "*.img.bz2",
    "*.raw.bz2",
];
const BACKUP_PATTERNS: &[&str] = &["*.img", "*.img.zst"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Start {
    Write {
        image: Option<PathBuf>,
        disk: Option<DiskId>,
    },
    Backup {
        disk: Option<DiskId>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Page {
    Write,
    Backup,
}

impl Page {
    const ALL: [Page; 2] = [Page::Write, Page::Backup];
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Picked {
    Inspecting(PathBuf),
    Ready(Image),
    Unreadable { path: PathBuf, reason: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Prompt {
    Erase,
    Abort,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Blocker {
    TooSmall,
    ReadOnly,
    Busy,
    HoldsTarget,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BackupTarget {
    pub(crate) path: PathBuf,
    overwrite: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Candidate {
    pub(crate) disk: Disk,
    pub(crate) blocker: Option<Blocker>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Run {
    pub(crate) page: Page,
    pub(crate) disk: Disk,
    pub(crate) method: Option<Method>,
    pub(crate) status: Status,
    pub(crate) ejected: bool,
}

#[derive(State)]
pub(crate) struct MediaState {
    services: Services,
    #[state]
    devices: Devices,
    page: Page,
    image: Option<Picked>,
    show_all: bool,
    chosen: Option<DiskId>,
    verify: bool,
    backup_to: Option<BackupTarget>,
    prompt: Option<Prompt>,
    run: Option<Run>,
    notice: Option<String>,
    closing: bool,
    #[untracked]
    job: Option<Job>,
    #[untracked]
    notifications: Notifications,
}

pub(crate) fn window(start: Start) -> Window<MediaState> {
    Window::new(
        move |sender: Sender<MediaState>| MediaState::new(&sender, start.clone()),
        view::view,
    )
    .title(tr!("files.media.title"))
    .size(580.0, 640.0)
    .min_size(480.0, 520.0)
    .on_start(MediaState::start)
    .on_close_request(MediaState::close_requested)
}

impl MediaState {
    fn new(sender: &Sender<MediaState>, start: Start) -> MediaState {
        let services = Services::attach(
            sender,
            |_: &mut MediaState, _: Vec<Location>| skip_view(),
            Devices::look,
            || Arc::new(rikka_mime::Database::load()),
        );
        let devices = Devices::new(&services, MediaState::device_finished);
        let (page, image, chosen) = match start {
            Start::Write { image, disk } => (Page::Write, image.map(Picked::Inspecting), disk),
            Start::Backup { disk } => (Page::Backup, None, disk),
        };
        MediaState {
            services,
            devices,
            page,
            image,
            show_all: false,
            chosen,
            verify: true,
            backup_to: None,
            prompt: None,
            run: None,
            notice: None,
            closing: false,
            job: None,
            notifications: Notifications::new(),
        }
    }

    fn start(&mut self) {
        self.devices.look();
        if let Some(Picked::Inspecting(path)) = &self.image {
            self.inspect(path.clone());
        }
        if let Some(disk) = self.chosen.as_ref().and_then(|id| self.services.disk(id)) {
            self.show_all = disk.kind != DriveKind::Removable;
        }
    }

    pub(crate) fn show_page(&mut self, index: usize) {
        if let Some(page) = Page::ALL.get(index) {
            motion::reshape();
            self.page = *page;
            self.notice = None;
        }
    }

    pub(crate) fn choose_image(&mut self) {
        let mut filter = Filter::named(tr!("files.media.image-filter").to_string());
        for pattern in IMAGE_PATTERNS {
            filter = filter.pattern(*pattern);
        }
        let chooser = Chooser::open(tr!("files.media.choose-image").to_string())
            .parent(window_identifier())
            .filter(filter);
        spawn_blocking(
            move || first_chosen(chooser.run()),
            |media: &mut MediaState, chosen: Result<Option<PathBuf>, String>| match chosen {
                Ok(Some(path)) => {
                    motion::reshape();
                    media.image = Some(Picked::Inspecting(path.clone()));
                    media.inspect(path);
                }
                Ok(None) => skip_view(),
                Err(reason) => media.notice = Some(wording::chooser_failure(&reason)),
            },
        );
    }

    fn inspect(&mut self, path: PathBuf) {
        spawn_blocking_keyed(
            INSPECTION,
            move || Image::inspect(&path).map_err(|error| (path, wording::media_failure(&error))),
            |media: &mut MediaState, inspected: Result<Image, (PathBuf, String)>| {
                motion::reshape();
                media.image = Some(match inspected {
                    Ok(image) => Picked::Ready(image),
                    Err((path, reason)) => Picked::Unreadable { path, reason },
                });
            },
        );
    }

    pub(crate) fn choose_backup_target(&mut self) {
        let mut filter = Filter::named(tr!("files.media.backup-filter").to_string());
        for pattern in BACKUP_PATTERNS {
            filter = filter.pattern(*pattern);
        }
        let name = self
            .chosen_disk()
            .map(|disk| wording::backup_name(&disk))
            .unwrap_or_default();
        let chooser = Chooser::save(tr!("files.media.choose-backup").to_string())
            .parent(window_identifier())
            .current_name(name)
            .filter(filter);
        spawn_blocking(
            move || first_chosen(chooser.run()),
            |media: &mut MediaState, chosen: Result<Option<PathBuf>, String>| match chosen {
                Ok(Some(path)) => media.backup_to = Some(with_backup_extension(path)),
                Ok(None) => skip_view(),
                Err(reason) => media.notice = Some(wording::chooser_failure(&reason)),
            },
        );
    }

    pub(crate) fn choose_disk(&mut self, index: usize) {
        let Some(candidate) = self.candidates().into_iter().nth(index) else {
            return;
        };
        if candidate.blocker.is_none() {
            self.chosen = Some(candidate.disk.id);
        }
    }

    pub(crate) fn toggle_all(&mut self, all: bool) {
        motion::reshape();
        self.show_all = all;
    }

    pub(crate) fn toggle_verify(&mut self, verify: bool) {
        self.verify = verify;
    }

    pub(crate) fn candidates(&self) -> Vec<Candidate> {
        let needed = match (&self.page, &self.image) {
            (Page::Write, Some(Picked::Ready(image))) => image.content_size(),
            _ => None,
        };
        let holding = match (&self.page, &self.backup_to) {
            (Page::Backup, Some(target)) => self.services.disk_holding(&target.path),
            _ => None,
        };
        self.services
            .disks()
            .into_iter()
            .filter(|disk| !disk.holds_system && disk.kind != DriveKind::Optical)
            .filter(|disk| self.show_all || disk.kind == DriveKind::Removable)
            .map(|disk| {
                let blocker = if self.services.is_disk_busy(&disk.id) {
                    Some(Blocker::Busy)
                } else if self.page == Page::Write && disk.read_only {
                    Some(Blocker::ReadOnly)
                } else if needed.is_some_and(|needed| needed > disk.size) {
                    Some(Blocker::TooSmall)
                } else if holding.as_ref() == Some(&disk.id) {
                    Some(Blocker::HoldsTarget)
                } else {
                    None
                };
                Candidate { disk, blocker }
            })
            .collect()
    }

    pub(crate) fn chosen_in<'a>(&self, candidates: &'a [Candidate]) -> Option<&'a Disk> {
        let chosen = self.chosen.as_ref()?;
        candidates
            .iter()
            .find(|candidate| candidate.disk.id == *chosen && candidate.blocker.is_none())
            .map(|candidate| &candidate.disk)
    }

    fn chosen_disk(&self) -> Option<Disk> {
        self.chosen_in(&self.candidates()).cloned()
    }

    pub(crate) fn ready_image(&self) -> Option<&Image> {
        match &self.image {
            Some(Picked::Ready(image)) => Some(image),
            _ => None,
        }
    }

    pub(crate) fn can_start(&self, candidates: &[Candidate]) -> bool {
        if self.chosen_in(candidates).is_none() {
            return false;
        }
        match self.page {
            Page::Write => self.ready_image().is_some(),
            Page::Backup => self.backup_to.is_some(),
        }
    }

    pub(crate) fn begin(&mut self) {
        if !self.can_start(&self.candidates()) {
            return;
        }
        match self.page {
            Page::Write => self.prompt = Some(Prompt::Erase),
            Page::Backup => self.start_backup(),
        }
    }

    pub(crate) fn confirm(&mut self) {
        match self.prompt.take() {
            Some(Prompt::Erase) => self.start_write(),
            Some(Prompt::Abort) => {
                if let Some(job) = &self.job {
                    job.cancel();
                }
            }
            None => {}
        }
    }

    pub(crate) fn dismiss_prompt(&mut self) {
        self.prompt = None;
        self.closing = false;
    }

    pub(crate) fn ask_abort(&mut self) {
        if self.job.is_some() {
            self.prompt = Some(Prompt::Abort);
        }
    }

    pub(crate) fn dismiss_notice(&mut self) {
        self.notice = None;
    }

    fn start_write(&mut self) {
        let (Some(image), Some(disk)) = (self.ready_image().cloned(), self.chosen_disk()) else {
            return;
        };
        let method = Some(image.method());
        let order = Order::Write {
            image,
            disk: disk.clone(),
            verify: self.verify,
        };
        self.launch(order, disk, method);
    }

    fn start_backup(&mut self) {
        let (Some(target), Some(disk)) = (self.backup_to.clone(), self.chosen_disk()) else {
            return;
        };
        let Some(format) = BackupFormat::from_path(&target.path) else {
            return;
        };
        let order = Order::Backup {
            disk: disk.clone(),
            to: target.path,
            format,
            overwrite: target.overwrite,
        };
        self.launch(order, disk, None);
    }

    fn launch(&mut self, order: Order, disk: Disk, method: Option<Method>) {
        self.services.working_disk(&disk.id, true);
        let disks: Arc<dyn Disks> = self.services.drives.clone();
        let job = Job::start(order, disks);
        stream_keyed(UPDATES, job.updates(), MediaState::updated);
        motion::reshape();
        self.notice = None;
        self.run = Some(Run {
            page: self.page,
            disk,
            method,
            status: job.status(),
            ejected: false,
        });
        self.job = Some(job);
    }

    fn updated(&mut self, status: Status) {
        let Some(run) = self.run.as_mut() else {
            skip_view();
            return;
        };
        if run.status.outcome.is_some() {
            skip_view();
            return;
        }
        let outcome = status.outcome.clone();
        run.status = status;
        if let Some(outcome) = outcome {
            self.finished(&outcome);
        }
    }

    fn finished(&mut self, outcome: &Outcome) {
        cancel(UPDATES);
        self.job = None;
        if self.prompt == Some(Prompt::Abort) {
            self.prompt = None;
        }
        motion::reshape();
        let Some(run) = &self.run else {
            return;
        };
        self.services.working_disk(&run.disk.id, false);
        self.devices.look();
        self.notify(
            wording::media_heading(run.page, outcome).to_string(),
            wording::media_detail(run.page, &run.disk, outcome)
                .unwrap_or_else(|| wording::disk_summary(&run.disk)),
        );
        if self.closing {
            request_window(WindowRequest::Close);
        }
    }

    fn notify(&self, summary: String, body: String) {
        let notification = Notification::new(summary)
            .body(body)
            .app_name(tr!("files.title").to_string())
            .desktop_entry(DESKTOP_ENTRY)
            .icon(Icon::named(DESKTOP_ENTRY));
        let notifications = self.notifications.clone();
        spawn(
            async move { notifications.notify(&notification).await },
            |_: &mut MediaState, sent: rikka_notify::Result<rikka_notify::Id>| {
                skip_view();
                if let Err(error) = sent {
                    tracing::warn!(%error, "failed to show the media notification");
                }
            },
        );
    }

    pub(crate) fn eject(&mut self) {
        let Some(run) = &self.run else {
            return;
        };
        self.devices.run(Command::EjectDisk(run.disk.id.clone()));
    }

    fn device_finished(&mut self, outcome: devices::Outcome) {
        let (devices::Kind::EjectDisk, devices::Subject::Disk(id)) =
            (outcome.kind, &outcome.subject)
        else {
            skip_view();
            return;
        };
        match outcome.failure {
            None => {
                if let Some(run) = self.run.as_mut().filter(|run| run.disk.id == *id) {
                    run.ejected = true;
                }
            }
            Some(error) => self.notice = Some(wording::device(&error)),
        }
    }

    pub(crate) fn again(&mut self) {
        motion::reshape();
        self.run = None;
    }

    pub(crate) fn close(&mut self) {
        request_window(WindowRequest::Close);
    }

    fn close_requested(&mut self) {
        if self.job.is_none() {
            request_window(WindowRequest::Close);
            return;
        }
        self.closing = true;
        self.prompt = Some(Prompt::Abort);
    }
}

impl std::fmt::Debug for MediaState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MediaState")
            .field("page", &self.page)
            .field("running", &self.job.is_some())
            .finish_non_exhaustive()
    }
}

fn first_chosen(
    response: rikka_dialog::Result<ChooserResponse>,
) -> Result<Option<PathBuf>, String> {
    match response {
        Ok(ChooserResponse::Files(paths)) => Ok(paths.into_iter().next()),
        Ok(ChooserResponse::Cancelled) => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

fn with_backup_extension(path: PathBuf) -> BackupTarget {
    if BackupFormat::from_path(&path).is_some() {
        return BackupTarget {
            path,
            overwrite: true,
        };
    }
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".");
    name.push(BackupFormat::Zstd.extension());
    BackupTarget {
        path: path.with_file_name(name),
        overwrite: false,
    }
}
