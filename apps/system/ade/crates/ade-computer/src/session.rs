use std::os::fd::OwnedFd;
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use rikka_capture::{Screen, ScreenWindow};
use rikka_watch::{Reach, Watches};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::process::{Pid, PidfdFlags, Signal, kill_process_group, pidfd_open};

use crate::display::Display;
use crate::environment::Environment;
use crate::error::{Error, Result, capture};
use crate::input::InputDriver;
use crate::launcher::Launcher;
use crate::sockets::Sockets;

const COMPOSITOR: &str = "rikka-compositor";

const STARTUP_TIMEOUT: Duration = Duration::from_secs(20);

const SHUTDOWN_GRACE: Duration = Duration::from_millis(1_500);

const DEFAULT_LOG_FILTER: &str = "warn,rikka_compositor=info";

const INHERITED_SESSION_VARIABLES: [&str; 4] = [
    "WAYLAND_DISPLAY",
    "WAYLAND_SOCKET",
    "DISPLAY",
    rikka_seam::net::SOCKET_ENV,
];

#[derive(Debug)]
pub(crate) struct Session {
    input: InputDriver,
    compositor: Compositor,
    launcher: Launcher,
    socket: PathBuf,
    environment: Environment,
    display: Display,
}

impl Session {
    pub(crate) fn start(display: Display, sockets: &Sockets) -> Result<Session> {
        let ready = sockets.environment_file();
        if let Err(error) = std::fs::remove_file(&ready)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            return Err(Error::Io(error));
        }
        let compositor = Compositor::spawn(display, sockets)?;
        compositor.wait_until_ready(sockets.folder(), &ready)?;
        let socket = sockets.socket();
        let input = InputDriver::connect(&socket, display.capture_size())?;
        Ok(Session {
            input,
            compositor,
            launcher: Launcher::default(),
            socket,
            environment: sockets.environment(),
            display,
        })
    }

    pub(crate) fn display(&self) -> Display {
        self.display
    }

    pub(crate) fn socket(&self) -> PathBuf {
        self.socket.clone()
    }

    pub(crate) fn input(&mut self) -> &mut InputDriver {
        &mut self.input
    }

    pub(crate) fn windows(&self) -> Result<Vec<ScreenWindow>> {
        let screen = Screen::connect_to(&self.socket).map_err(capture)?;
        Ok(screen.windows())
    }

    pub(crate) fn launch(&mut self, command: &str) -> Result<u32> {
        self.launcher.launch(
            command,
            Some(&self.environment),
            self.compositor.pid.as_raw_pid(),
        )
    }

    pub(crate) fn is_running(&self) -> bool {
        self.compositor.is_running()
    }
}

#[derive(Debug)]
struct Compositor {
    child: Child,
    pid: Pid,
    pidfd: OwnedFd,
}

impl Compositor {
    fn spawn(display: Display, sockets: &Sockets) -> Result<Compositor> {
        let mut command = Command::new(compositor_program());
        command
            .arg(format!(
                "--headless={}x{}",
                display.width(),
                display.height()
            ))
            .stdin(Stdio::null())
            .process_group(0);
        for variable in INHERITED_SESSION_VARIABLES {
            command.env_remove(variable);
        }
        if std::env::var_os("RUST_LOG").is_none() {
            command.env("RUST_LOG", DEFAULT_LOG_FILTER);
        }
        unsafe {
            command.pre_exec(|| {
                rustix::process::set_parent_process_death_signal(Some(Signal::TERM))?;
                Ok(())
            });
        }

        let mut child = sockets
            .handover()
            .and_then(|handover| handover.spawn(command))
            .map_err(Error::Spawn)?;
        let pid = Pid::from_child(&child);
        match pidfd_open(pid, PidfdFlags::empty()) {
            Ok(pidfd) => Ok(Compositor { child, pid, pidfd }),
            Err(error) => {
                child.kill().map_err(Error::Io)?;
                child.wait().map_err(Error::Io)?;
                Err(Error::Io(error.into()))
            }
        }
    }

    fn wait_until_ready(&self, folder: &Path, ready: &Path) -> Result<()> {
        let mut watch = Watches::new().map_err(std::io::Error::other)?;
        watch
            .watch(folder, Reach::Entries)
            .map_err(std::io::Error::other)?;

        let deadline = Instant::now() + STARTUP_TIMEOUT;
        loop {
            if ready.exists() {
                return Ok(());
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(Error::StartupTimeout(STARTUP_TIMEOUT));
            }
            if self.wait_for(&watch, remaining)? {
                tracing::warn!("headless compositor exited during startup");
                return Err(Error::Stopped);
            }
            watch.read().map_err(std::io::Error::other)?;
        }
    }

    fn wait_for(&self, watch: &Watches, timeout: Duration) -> Result<bool> {
        let timeout = timespec(timeout);
        let mut fds = [
            PollFd::new(&self.pidfd, PollFlags::IN),
            PollFd::new(watch, PollFlags::IN),
        ];
        match poll(&mut fds, Some(&timeout)) {
            Ok(_) | Err(rustix::io::Errno::INTR) => {}
            Err(error) => return Err(Error::Io(error.into())),
        }
        Ok(!fds[0].revents().is_empty())
    }

    fn is_running(&self) -> bool {
        !exited_within(&self.pidfd, Duration::ZERO)
    }

    fn signal(&self, signal: Signal) {
        if let Err(error) = kill_process_group(self.pid, signal)
            && error != rustix::io::Errno::SRCH
        {
            tracing::warn!(%error, ?signal, "failed to signal compositor process group");
        }
    }
}

impl Drop for Compositor {
    fn drop(&mut self) {
        self.signal(Signal::TERM);
        if !exited_within(&self.pidfd, SHUTDOWN_GRACE) {
            self.signal(Signal::KILL);
        }
        if let Err(error) = self.child.wait() {
            tracing::warn!(%error, "failed to reap compositor");
        }
    }
}

fn exited_within(pidfd: &OwnedFd, timeout: Duration) -> bool {
    let timeout = timespec(timeout);
    let mut fds = [PollFd::new(pidfd, PollFlags::IN)];
    matches!(poll(&mut fds, Some(&timeout)), Ok(1))
}

fn timespec(timeout: Duration) -> Timespec {
    Timespec::try_from(timeout).expect("timeout should fit in a timespec")
}

fn compositor_program() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join(COMPOSITOR)))
        .filter(|path| path.is_file())
        .unwrap_or_else(|| PathBuf::from(COMPOSITOR))
}
