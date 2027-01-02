use std::path::PathBuf;
use std::sync::Arc;

use rikka_app::prelude::*;
use rikka_app::quit;
use rikka_format::format_bytes;
use rikka_nt_home::{Base, Installation};
use rikka_nt_launch::{Launcher, Preparation};
use rikka_nt_provision::{Failure, Progress, Provision, Step};

use crate::invocation;

const TERMS: &str = "https://www.microsoft.com/useterms";
const DOWNLOAD: &str = "windows-download";

#[derive(Clone, Debug)]
pub(crate) enum Stage {
    Reading,
    Offer,
    Downloading(Option<Progress>),
    Preparing(Preparation),
    Stranger(Stranger),
    Failed(String),
}

#[derive(Clone, Debug)]
pub(crate) struct Stranger {
    pub(crate) name: String,
    pub(crate) folder: String,
    pub(crate) maker: Option<String>,
}

impl Stranger {
    fn read(file: &std::path::Path) -> Self {
        let name = file.file_name().unwrap_or_default();
        let folder = file.parent().unwrap_or(file);
        Self {
            name: name.to_string_lossy().into_owned(),
            folder: folder.display().to_string(),
            maker: rikka_nt_home::program_maker(file),
        }
    }
}

#[derive(State)]
pub(crate) struct Opener {
    #[untracked]
    sender: Sender<Self>,
    #[untracked]
    launcher: Arc<Launcher>,
    file: Option<PathBuf>,
    #[untracked]
    provision: Option<Provision>,
    #[untracked]
    usable: Option<Installation>,
    pub(crate) stage: Stage,
}

type Known = (Installation, Option<Base>);

fn explain(failure: &Failure) -> String {
    let label = match failure {
        Failure::Download => tr!("windows.failed.download"),
        Failure::Changed => tr!("windows.failed.changed"),
        Failure::Space { needed, free } => tr!(
            "windows.failed.space",
            needed = &format_bytes(*needed),
            free = &format_bytes(*free)
        ),
        Failure::Busy => tr!("windows.failed.busy"),
        Failure::Refused => tr!("windows.failed.refused"),
        failure => tr!("windows.failed.other", reason = &failure.to_string()),
    };
    label.to_string()
}

impl Opener {
    pub(crate) fn new(sender: Sender<Self>, launcher: Launcher, file: Option<PathBuf>) -> Self {
        Self {
            sender,
            launcher: Arc::new(launcher),
            file,
            provision: None,
            usable: None,
            stage: Stage::Reading,
        }
    }

    pub(crate) fn start(&mut self) {
        let launcher = self.launcher.clone();
        spawn_blocking(
            move || Ok((launcher.home().read()?, launcher.home().incomplete_base()?)),
            |opener: &mut Opener, known: rikka_nt_home::Result<Known>| match known {
                Ok((known, _)) if known.base.is_none() => opener.stage = Stage::Offer,
                Ok((known, Some(incomplete))) => {
                    opener.usable = Some(known);
                    opener.download_in(&incomplete.manifest.language);
                }
                Ok((known, None)) => opener.use_installed(&known),
                Err(error) => opener.fail(&error),
            },
        );
    }

    fn use_installed(&mut self, known: &Installation) {
        if known.config.is_ready && known.config.has_runtimes {
            self.meet();
        } else {
            self.prepare();
        }
    }

    fn fail(&mut self, error: &dyn std::fmt::Display) {
        let reason = error.to_string();
        self.stage = Stage::Failed(tr!("windows.failed.other", reason = &reason).to_string());
    }

    pub(crate) fn read_terms(&mut self) {
        if let Err(error) = rikka_open::open(TERMS) {
            self.fail(&error);
        }
    }

    pub(crate) fn download(&mut self) {
        self.download_in(&rikka_i18n::current_locale().to_string());
    }

    fn download_in(&mut self, language: &str) {
        let own = self.launcher.home().own_bases();
        let provision = Provision::start(language, own);
        stream_keyed(DOWNLOAD, provision.updates(), Self::follow);
        self.provision = Some(provision);
        self.stage = Stage::Downloading(None);
    }

    fn follow(&mut self, step: Step) {
        if let Step::Running(progress) = step {
            self.stage = Stage::Downloading(Some(progress));
            return;
        }
        self.provision = None;
        let usable = self.usable.take();
        match (step, usable) {
            (Step::Failed(failure), Some(usable)) => {
                tracing::warn!(%failure, "Windows stays without newer parts");
                self.use_installed(&usable);
            }
            (_, Some(usable)) => self.use_installed(&usable),
            (Step::Failed(Failure::Cancelled), None) => self.stage = Stage::Offer,
            (Step::Failed(failure), None) => self.stage = Stage::Failed(explain(&failure)),
            (_, None) => self.prepare(),
        }
    }

    pub(crate) fn pause(&mut self) {
        if let Some(provision) = &self.provision {
            provision.cancel();
        }
    }

    fn prepare(&mut self) {
        self.stage = Stage::Preparing(Preparation::Windows);
        let launcher = self.launcher.clone();
        let sender = self.sender.clone();
        spawn_blocking(
            move || {
                launcher.prepare(|step| {
                    let show = move |opener: &mut Opener| opener.stage = Stage::Preparing(step);
                    let _ = sender.send(show);
                })
            },
            |opener: &mut Opener, done: rikka_nt_launch::Result<()>| match done {
                Ok(()) => opener.meet(),
                Err(error) => opener.fail(&error),
            },
        );
    }

    fn meet(&mut self) {
        let Some(file) = self.file.clone() else {
            return quit();
        };
        if self.launcher.knows(&file) {
            return self.run();
        }
        spawn_blocking(
            move || Stranger::read(&file),
            |opener: &mut Opener, stranger: Stranger| {
                opener.stage = Stage::Stranger(stranger);
            },
        );
    }

    pub(crate) fn trust(&mut self) {
        let Some(file) = &self.file else {
            return;
        };
        match self.launcher.remember(file) {
            Ok(()) => self.run(),
            Err(error) => self.fail(&error),
        }
    }

    fn run(&mut self) {
        let Some(file) = &self.file else {
            return;
        };
        match self.launcher.start(&invocation(file)) {
            Ok(()) => quit(),
            Err(error) => self.fail(&error),
        }
    }

    pub(crate) fn leave(&mut self) {
        quit();
    }
}
