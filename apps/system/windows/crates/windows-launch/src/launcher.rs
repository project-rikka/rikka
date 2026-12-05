use std::ffi::OsString;
use std::os::fd::AsFd as _;

use windows_prefix::{ExclusiveLock, Prefix, PrefixId, WindowsSettings};
use windows_runner::Runner;
use windows_runtime::InstalledRuntime;
use windows_settings::LaunchSettings;

use crate::capabilities::Capabilities;
use crate::error::{Error, Result};
use crate::host::Host;
use crate::label::Label;
use crate::plan::{self, Context, Kind, Plan, Request, Skipped, Wineserver};
use crate::session::{Ended, Exit, Listing, Session, Supervisor};
use crate::target::{self, Target};

const SETUP_PROGRAM: &str = "wineboot.exe";

const STOP_LABEL: &str = "prefix";

const KILL_EXITS: [Exit; 2] = [Exit::Code(0), Exit::Code(1)];

const WAIT_EXITS: [Exit; 1] = [Exit::Code(0)];

#[derive(Clone, Copy, Debug)]
pub struct Setup<'a> {
    pub runner: &'a Runner,
    pub runtime: &'a InstalledRuntime,
    pub prefix: &'a Prefix,
}

#[derive(Debug)]
pub struct Started {
    pub session: Session,
    pub skipped: Vec<Skipped>,
}

#[derive(Clone, Debug)]
pub struct Launcher {
    host: Host,
    supervisor: Supervisor,
    environment: Vec<(OsString, OsString)>,
}

impl Launcher {
    #[must_use]
    pub fn new(host: Host, supervisor: Supervisor) -> Launcher {
        Launcher {
            host,
            supervisor,
            environment: std::env::vars_os().collect(),
        }
    }

    #[must_use]
    pub fn with_environment<N, V>(
        mut self,
        environment: impl IntoIterator<Item = (N, V)>,
    ) -> Launcher
    where
        N: Into<OsString>,
        V: Into<OsString>,
    {
        self.environment = environment
            .into_iter()
            .map(|(name, value)| (name.into(), value.into()))
            .collect();
        self
    }

    #[must_use]
    pub fn host(&self) -> &Host {
        &self.host
    }

    #[must_use]
    pub fn supervisor(&self) -> &Supervisor {
        &self.supervisor
    }

    #[must_use]
    pub fn capabilities(&self, runner: &Runner) -> Capabilities {
        Capabilities::inspect(runner, &self.host)
    }

    pub fn plan(&self, setup: &Setup<'_>, request: &Request) -> Result<Plan> {
        let grants = setup.prefix.metadata()?.grants;
        let capabilities = self.capabilities(setup.runner);
        plan::plan(
            &Context {
                runner: setup.runner,
                runtime: setup.runtime,
                prefix: setup.prefix,
                grants: &grants,
                host: &self.host,
                capabilities: &capabilities,
            },
            request,
            self.environment.iter().cloned(),
        )
    }

    pub fn initialize(
        &self,
        setup: &Setup<'_>,
        settings: &WindowsSettings,
        label: &Label,
    ) -> Result<Ended> {
        let prefix = setup.prefix;
        let lock = exclusive(prefix)?;
        let request = Request {
            target: Target::Prefix {
                windows_path: SETUP_PROGRAM.to_owned(),
            },
            arguments: Vec::new(),
            working_directory: None,
            kind: Kind::Setup,
            settings: LaunchSettings::default(),
        };
        let plan = self.plan(setup, &request)?;
        let ended = self
            .supervisor
            .spawn(
                &plan.command,
                label,
                prefix.id(),
                &[lock.as_fd()],
                Listing::Listed,
            )?
            .wait()?;
        if ended.exit != Exit::Code(0) || !prefix.is_initialized() {
            return Err(Error::SetupFailed {
                prefix: prefix.id().clone(),
                exit: ended.exit,
            });
        }
        lock.isolate()?;
        lock.apply_settings(settings)?;
        Ok(ended)
    }

    pub fn launch(&self, setup: &Setup<'_>, request: &Request, label: &Label) -> Result<Started> {
        let prefix = setup.prefix;
        let folder = request.target.host_folder()?;
        let mut request = request.clone();
        match prefix.try_lock_exclusive()? {
            Some(lock) => {
                if let Some(folder) = folder {
                    let mut grants = prefix.metadata()?.grants;
                    if let Some(grant) = target::folder_grant(&grants, folder)? {
                        grants.push(grant);
                        lock.set_grants(grants)?;
                    }
                }
                lock.isolate()?;
            }
            None => {
                if request.kind == Kind::Program {
                    request.kind = Kind::Concurrent;
                }
                if let Some(folder) = folder
                    && target::folder_grant(&prefix.metadata()?.grants, folder)?.is_some()
                {
                    return Err(Error::PrefixBusy {
                        prefix: prefix.id().clone(),
                    });
                }
            }
        }
        let shared = prefix.try_lock_shared()?.ok_or_else(|| Error::PrefixBusy {
            prefix: prefix.id().clone(),
        })?;
        let plan = self.plan(setup, &request)?;
        let session = self.supervisor.spawn(
            &plan.command,
            label,
            prefix.id(),
            &[shared.as_fd()],
            Listing::Listed,
        )?;
        Ok(Started {
            session,
            skipped: plan.skipped,
        })
    }

    pub fn run_tool(
        &self,
        setup: &Setup<'_>,
        target: Target,
        arguments: Vec<OsString>,
        settings: LaunchSettings,
        label: &Label,
    ) -> Result<Ended> {
        let request = Request {
            target,
            arguments,
            working_directory: None,
            kind: Kind::Tool,
            settings,
        };
        self.launch(setup, &request, label)?.session.wait()
    }

    pub fn stop(&self, setup: &Setup<'_>) -> Result<()> {
        let prefix = setup.prefix;
        let label = Label::new(format!("{STOP_LABEL}-{}", prefix.id()))?;
        let grants = prefix.metadata()?.grants;
        let capabilities = self.capabilities(setup.runner);
        let context = Context {
            runner: setup.runner,
            runtime: setup.runtime,
            prefix,
            grants: &grants,
            host: &self.host,
            capabilities: &capabilities,
        };
        for (action, accepted) in [
            (Wineserver::Kill, KILL_EXITS.as_slice()),
            (Wineserver::Wait, WAIT_EXITS.as_slice()),
        ] {
            let command =
                plan::plan_wineserver(&context, action, self.environment.iter().cloned())?;
            let ended = self
                .supervisor
                .spawn(&command, &label, prefix.id(), &[], Listing::Hidden)?
                .wait()?;
            if !accepted.contains(&ended.exit) {
                return Err(Error::StopFailed {
                    prefix: prefix.id().clone(),
                    exit: ended.exit,
                });
            }
        }
        Ok(())
    }

    pub fn is_running(&self, prefix: &PrefixId) -> Result<bool> {
        self.supervisor.is_running(prefix)
    }
}

fn exclusive(prefix: &Prefix) -> Result<ExclusiveLock> {
    prefix
        .try_lock_exclusive()?
        .ok_or_else(|| Error::PrefixBusy {
            prefix: prefix.id().clone(),
        })
}
