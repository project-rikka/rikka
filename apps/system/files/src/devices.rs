use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use files_config::Config;
use files_core::Location;
use files_drives::{
    DiskId, DriveKind, Drives, Error, FormatRequest, Survey, Target, Volume, VolumeId,
};
use rikka_app::prelude::*;

use crate::services::{Services, SharedServices};

#[derive(Clone, Debug)]
pub(crate) enum Command {
    Mount { id: VolumeId, open: bool },
    Unmount(VolumeId),
    Eject(VolumeId),
    EjectDisk(DiskId),
    Unlock { id: VolumeId, passphrase: String },
    Lock(VolumeId),
    Format(FormatRequest),
    MountImage(PathBuf),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Mount,
    Unmount,
    Eject,
    EjectDisk,
    Unlock,
    Lock,
    Format,
    MountImage,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Subject {
    Volume(VolumeId),
    Disk(DiskId),
    Nothing,
}

impl Subject {
    pub(crate) fn block(&self) -> Option<&str> {
        match self {
            Self::Volume(id) => Some(id.as_str()),
            Self::Disk(id) => Some(id.as_str()),
            Self::Nothing => None,
        }
    }
}

impl Command {
    fn kind(&self) -> Kind {
        match self {
            Self::Mount { .. } => Kind::Mount,
            Self::Unmount(_) => Kind::Unmount,
            Self::Eject(_) => Kind::Eject,
            Self::EjectDisk(_) => Kind::EjectDisk,
            Self::Unlock { .. } => Kind::Unlock,
            Self::Lock(_) => Kind::Lock,
            Self::Format(_) => Kind::Format,
            Self::MountImage(_) => Kind::MountImage,
        }
    }

    fn subject(&self) -> Subject {
        match self {
            Self::Mount { id, .. }
            | Self::Unmount(id)
            | Self::Eject(id)
            | Self::Unlock { id, .. }
            | Self::Lock(id) => Subject::Volume(id.clone()),
            Self::EjectDisk(id) => Subject::Disk(id.clone()),
            Self::Format(request) => match &request.target {
                Target::Volume(id) => Subject::Volume(id.clone()),
                Target::Disk { id, .. } => Subject::Disk(id.clone()),
            },
            Self::MountImage(_) => Subject::Nothing,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Outcome {
    pub(crate) kind: Kind,
    pub(crate) subject: Subject,
    pub(crate) failure: Option<Error>,
    pub(crate) open: Option<Location>,
    pub(crate) unlocked: Option<VolumeId>,
}

impl Outcome {
    fn new(command: &Command) -> Self {
        Self {
            kind: command.kind(),
            subject: command.subject(),
            failure: None,
            open: None,
            unlocked: None,
        }
    }
}

#[derive(State)]
pub(crate) struct Devices {
    #[untracked]
    places: Rc<SharedServices>,
    #[untracked]
    automount: Option<Config>,
    #[untracked]
    finished: Handler<(Outcome,)>,
}

impl Devices {
    pub(crate) fn new<M>(
        services: &Services,
        on_finished: impl IntoHandler<(Outcome,), (), M>,
    ) -> Self {
        let on_finished = on_finished.into_handler();
        Self {
            places: services.shared(),
            automount: None,
            finished: Handler::relaying(move |reach, (outcome,)| {
                let outcome = reach.get::<Devices>()?.finished(outcome);
                on_finished.call(reach, (outcome,))
            }),
        }
    }

    #[must_use]
    pub(crate) fn automounting(mut self) -> Self {
        self.automount = Some(Config::load());
        self
    }

    pub(crate) fn look(&mut self) {
        let drives = Arc::clone(&self.places.drives);
        spawn_blocking(move || drives.survey(), Devices::surveyed);
    }

    pub(crate) fn run(&mut self, command: Command) {
        self.mark(&command.subject(), true);
        let drives = Arc::clone(&self.places.drives);
        spawn_blocking(
            move || run_command(&drives, &command),
            self.finished.clone(),
        );
    }

    fn mark(&self, subject: &Subject, running: bool) {
        match subject {
            Subject::Volume(id) => self.places.working(id, running),
            Subject::Disk(id) => self.places.working_disk(id, running),
            Subject::Nothing => {}
        }
    }

    fn surveyed(&mut self, survey: Survey) {
        let arrived = automountable(&survey.volumes);
        self.places.adopt(survey);
        if !self.automount.as_mut().is_some_and(Config::automount) {
            return;
        }
        for id in self.places.claim_automount(arrived) {
            self.run(Command::Mount { id, open: false });
        }
    }

    fn finished(&mut self, mut outcome: Outcome) -> Outcome {
        self.mark(&outcome.subject, false);
        self.look();
        if let Some(id) = outcome.unlocked.take() {
            self.run(Command::Mount { id, open: true });
        }
        outcome
    }
}

impl std::fmt::Debug for Devices {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Devices")
            .field("automount", &self.automount.is_some())
            .finish_non_exhaustive()
    }
}

fn run_command(drives: &Drives, command: &Command) -> Outcome {
    let mut outcome = Outcome::new(command);
    match command {
        Command::Mount { id, open } => match drives.mount(id, *open) {
            Ok(at) => outcome.open = open.then(|| Location::from_path(at)),
            Err(error) => outcome.failure = Some(error),
        },
        Command::Unmount(id) => outcome.failure = drives.unmount(id).err(),
        Command::Eject(id) => outcome.failure = drives.eject(id).err(),
        Command::EjectDisk(id) => outcome.failure = drives.eject_disk(id).err(),
        Command::Lock(id) => outcome.failure = drives.lock(id).err(),
        Command::Unlock { id, passphrase } => match drives.unlock(id, passphrase) {
            Ok(opened) => outcome.unlocked = Some(opened),
            Err(error) => outcome.failure = Some(error),
        },
        Command::Format(request) => match drives.format(request) {
            Ok(created) => {
                if let Err(error) = drives.mount(&created, true) {
                    tracing::warn!(%error, "failed to mount the formatted volume");
                }
            }
            Err(error) => outcome.failure = Some(error),
        },
        Command::MountImage(path) => match mount_image(drives, path) {
            Ok(at) => outcome.open = Some(Location::from_path(at)),
            Err(error) => outcome.failure = Some(error),
        },
    }
    outcome
}

fn mount_image(drives: &Drives, path: &std::path::Path) -> Result<PathBuf, Error> {
    let attached = drives.attach_image(path)?;
    drives.mount(&attached.volume, true).inspect_err(|_| {
        if !attached.created {
            return;
        }
        if let Err(error) = drives.detach_image(&attached.volume) {
            tracing::warn!(%error, "failed to detach an image that did not mount");
        }
    })
}

fn automountable(volumes: &[Volume]) -> Vec<VolumeId> {
    volumes
        .iter()
        .filter(|volume| volume.kind == DriveKind::Removable || volume.kind == DriveKind::Optical)
        .filter(|volume| volume.actions.mount && !volume.is_locked())
        .map(|volume| volume.id.clone())
        .collect()
}
