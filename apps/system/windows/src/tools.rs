use std::ffi::OsString;
use std::os::fd::OwnedFd;
use std::sync::Arc;

use rikka_app::prelude::*;
use rikka_sync::Mutex;
use rustix::event::{PollFd, PollFlags, poll};
use rustix::io::Errno;
use windows_deps::{Executor, ExecutorError, ExitCode, Invocation, Program};
use windows_launch::{Ended, Exit, Kind, Label, Launcher, Request, Session, Setup, Target};
use windows_prefix::DllMode;
use windows_settings::LaunchSettings;

use crate::services::{Outcome, failed};

const DLL_OVERRIDES: &str = "WINEDLLOVERRIDES";

pub(crate) fn wait_exit(pidfd: &OwnedFd) -> std::io::Result<()> {
    loop {
        let mut watched = [PollFd::new(pidfd, PollFlags::IN)];
        match poll(&mut watched, None) {
            Ok(_) => return Ok(()),
            Err(Errno::INTR) => {}
            Err(errno) => return Err(errno.into()),
        }
    }
}

pub(crate) fn duplicate_pidfd(session: &Session) -> Outcome<Option<OwnedFd>> {
    session
        .pidfd()
        .map(|pidfd| pidfd.try_clone_to_owned())
        .transpose()
        .map_err(failed)
}

pub(crate) fn run_waiting(
    launcher: &Launcher,
    setup: &Setup<'_>,
    request: &Request,
    label: &Label,
    cancel: &CancelToken,
) -> Outcome<Ended> {
    if cancel.is_cancelled() {
        return Err(tr!("windows.error.cancelled").to_string());
    }
    let started = launcher.launch(setup, request, label).map_err(failed)?;
    let pidfd = duplicate_pidfd(&started.session)?;
    let session = Arc::new(Mutex::new(started.session));
    let stopped = Arc::clone(&session);
    cancel.on_cancel(move || {
        let spawned = std::thread::Builder::new()
            .name("rikka-windows-stop".to_owned())
            .spawn(move || {
                if let Err(error) = stopped.lock().stop() {
                    tracing::warn!("failed to stop a cancelled program: {error}");
                }
            });
        if let Err(error) = spawned {
            tracing::warn!("failed to start the stop thread: {error}");
        }
    });
    if let Some(pidfd) = pidfd {
        wait_exit(&pidfd).map_err(failed)?;
    }
    let ended = session.lock().try_wait().map_err(failed)?;
    ended.ok_or_else(|| tr!("windows.error.unknown-exit").to_string())
}

pub(crate) struct ToolRunner<'a> {
    launcher: &'a Launcher,
    setup: Setup<'a>,
    label: Label,
}

impl<'a> ToolRunner<'a> {
    pub(crate) fn new(launcher: &'a Launcher, setup: Setup<'a>, label: Label) -> ToolRunner<'a> {
        ToolRunner {
            launcher,
            setup,
            label,
        }
    }
}

impl Executor for ToolRunner<'_> {
    fn run(
        &mut self,
        invocation: &Invocation,
        cancel: &CancelToken,
    ) -> Result<ExitCode, ExecutorError> {
        let target = match &invocation.program {
            Program::Windows(windows_path) => Target::Prefix {
                windows_path: windows_path.clone(),
            },
            Program::Host(path) => Target::Host { path: path.clone() },
        };
        let mut settings = LaunchSettings::default();
        if !invocation.dll_overrides.is_empty() {
            let overrides = invocation
                .dll_overrides
                .iter()
                .map(|dll| format!("{}={}", dll.name, override_mode(dll.mode)))
                .collect::<Vec<_>>()
                .join(";");
            settings
                .environment
                .insert(DLL_OVERRIDES.to_owned(), overrides);
        }
        let request = Request {
            target,
            arguments: invocation.arguments.iter().map(OsString::from).collect(),
            working_directory: None,
            kind: Kind::Tool,
            settings,
        };
        let ended = run_waiting(self.launcher, &self.setup, &request, &self.label, cancel)?;
        match ended.exit {
            Exit::Code(code) => Ok(ExitCode(code.cast_unsigned())),
            Exit::Signal(signal) => Err(tr!("windows.error.signal", signal = &signal.to_string())
                .to_string()
                .into()),
            Exit::Unknown => Err(tr!("windows.error.unknown-exit").to_string().into()),
        }
    }

    fn shut_down(&mut self) -> Result<(), ExecutorError> {
        self.launcher.stop(&self.setup).map_err(Into::into)
    }
}

fn override_mode(mode: DllMode) -> &'static str {
    match mode {
        DllMode::Native => "n",
        DllMode::Builtin => "b",
        DllMode::NativeBuiltin => "n,b",
        DllMode::BuiltinNative => "b,n",
        DllMode::Disabled => "",
    }
}
