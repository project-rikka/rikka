use std::ffi::OsString;
use std::io;
use std::os::fd::{AsFd, OwnedFd};
use std::path::PathBuf;
use std::process::{Child, ExitStatus};

use rikka_compositor_reactor::{Interest, Token};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::process::{Pid, PidfdFlags, Signal, kill_process, pidfd_open};

use crate::context::{SessionCtx, session_ctx, session_ref};
use crate::state::Compositor;

use super::desktop::STOP_TIMEOUT;

#[derive(Debug, Default)]
pub(crate) struct Program {
    command: Vec<OsString>,
    running: Option<Running>,
    ended: Option<Ending>,
}

#[derive(Debug)]
struct Running {
    child: Child,
    pidfd: OwnedFd,
    exit_watch: Token,
}

#[derive(Debug)]
pub(crate) enum Ending {
    Succeeded,
    Failed(ProgramFailure),
}

#[derive(Debug, thiserror::Error)]
pub enum ProgramFailure {
    #[error("cannot start {}: {source}", program.display())]
    Spawn {
        program: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("cannot watch the session program: {0}")]
    Watch(#[source] io::Error),
    #[error("the session program ended with {0}")]
    Exited(ExitStatus),
    #[error("cannot reap the session program: {0}")]
    Reap(#[source] io::Error),
}

impl Program {
    pub(crate) fn new(command: Vec<OsString>) -> Program {
        Program {
            command,
            running: None,
            ended: None,
        }
    }

    pub(crate) fn take_ending(&mut self) -> Option<Ending> {
        self.ended.take()
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        let Some(running) = &mut self.running else {
            return;
        };
        signal(&running.child, Signal::TERM);
        if !exits_within(&running.pidfd) {
            tracing::warn!(
                timeout_s = STOP_TIMEOUT.as_secs(),
                "session program ignored SIGTERM; killing it"
            );
            signal(&running.child, Signal::KILL);
        }
        if let Err(error) = running.child.wait() {
            tracing::warn!(%error, "cannot reap the session program");
        }
    }
}

fn signal(child: &Child, signal: Signal) {
    if let Err(error) = kill_process(Pid::from_child(child), signal) {
        tracing::warn!(%error, pid = child.id(), "cannot signal the session program");
    }
}

fn exits_within(pidfd: &OwnedFd) -> bool {
    let timeout = Timespec::try_from(STOP_TIMEOUT).expect("STOP_TIMEOUT fits a timespec");
    let mut polled = [PollFd::new(pidfd, PollFlags::IN)];
    loop {
        match poll(&mut polled, Some(&timeout)) {
            Ok(ready) => return ready > 0,
            Err(rustix::io::Errno::INTR) => continue,
            Err(error) => {
                tracing::warn!(%error, "cannot wait for the session program");
                return false;
            }
        }
    }
}

impl SessionCtx<'_> {
    pub(crate) fn start_program(&mut self) {
        let Some((program, arguments)) = self.session.program.command.split_first() else {
            return;
        };
        let program = PathBuf::from(program);
        let mut command = session_ref!(self).session_command(&program);
        command.args(arguments);
        let child = match command.spawn() {
            Ok(child) => child,
            Err(source) => {
                return self.end_session(Ending::Failed(ProgramFailure::Spawn { program, source }));
            }
        };
        let watched = pidfd_open(Pid::from_child(&child), PidfdFlags::empty())
            .map_err(io::Error::from)
            .and_then(|pidfd| {
                let exit = self.core.reactor.watch(
                    pidfd.as_fd(),
                    Interest::READABLE,
                    |compositor: &mut Compositor, _| session_ctx!(compositor).program_exited(),
                )?;
                Ok((pidfd, exit))
            });
        match watched {
            Ok((pidfd, exit_watch)) => {
                tracing::info!(program = %program.display(), pid = child.id(), "session program started");
                self.session.program.running = Some(Running {
                    child,
                    pidfd,
                    exit_watch,
                });
            }
            Err(error) => {
                let mut child = child;
                if let Err(error) = child.kill().and_then(|()| child.wait().map(drop)) {
                    tracing::warn!(%error, "cannot reap the session program");
                }
                self.end_session(Ending::Failed(ProgramFailure::Watch(error)));
            }
        }
    }

    fn program_exited(&mut self) {
        let Some(mut running) = self.session.program.running.take() else {
            return;
        };
        self.core.reactor.remove(running.exit_watch);
        let ending = match running.child.wait() {
            Ok(status) if status.success() => Ending::Succeeded,
            Ok(status) => Ending::Failed(ProgramFailure::Exited(status)),
            Err(error) => Ending::Failed(ProgramFailure::Reap(error)),
        };
        self.end_session(ending);
    }

    fn end_session(&mut self, ending: Ending) {
        match &ending {
            Ending::Succeeded => tracing::info!("session program finished; ending the session"),
            Ending::Failed(failure) => tracing::error!("{failure}; ending the session"),
        }
        self.session.program.ended = Some(ending);
        self.core.stop();
    }
}
