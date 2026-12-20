use std::os::fd::AsFd;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use rikka_worker::wait_readable;
use rustix::process::{Pid, PidfdFlags, Signal, kill_process_group, pidfd_open};

pub(crate) const PATIENCE: Duration = Duration::from_secs(30);

pub(crate) fn succeeded(command: &mut Command, patience: Duration) -> bool {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0);
    let Ok(mut child) = command.spawn() else {
        return false;
    };
    let leader = Pid::from_child(&child);

    let Ok(pidfd) = pidfd_open(leader, PidfdFlags::empty()) else {
        return child.wait().is_ok_and(|status| status.success());
    };
    let ended = wait_readable(pidfd.as_fd(), Some(Instant::now() + patience)).unwrap_or(false);
    kill_process_group(leader, Signal::KILL).ok();
    let status = child.wait();
    ended && status.is_ok_and(|status| status.success())
}
