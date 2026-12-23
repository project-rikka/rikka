use std::io;
use std::os::fd::OwnedFd;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use rikka_assist::HostLine;
use rikka_embed::Embed;
use rustix::process::{Pid, PidfdFlags, Signal, pidfd_open, pidfd_send_signal};

const SEAM_SOCKET: &str = rikka_seam::net::SOCKET_ENV;

static NEXT_TAG: AtomicU64 = AtomicU64::new(1);

#[derive(Debug)]
pub(crate) struct Process(OwnedFd);

impl Process {
    pub(crate) fn start(
        program: &std::path::Path,
        embed: &Embed,
    ) -> io::Result<(Process, Child, HostLine)> {
        let mut command = Command::new(program);
        command.stdin(Stdio::null()).stdout(Stdio::null());
        embed.host(&mut command);
        if let Some(seam) = rikka_seam::net::socket_path() {
            command.env(SEAM_SOCKET, seam);
        }
        let tag = NEXT_TAG.fetch_add(1, Ordering::Relaxed);
        command.env(
            rikka_instance::TAG_ENV,
            format!("ade-{}-{tag}", std::process::id()),
        );
        let line = HostLine::open(&mut command)?;
        let mut child = command.spawn()?;
        match pidfd_open(Pid::from_child(&child), PidfdFlags::empty()) {
            Ok(process) => Ok((Process(process), child, line)),
            Err(error) => {
                child.kill()?;
                child.wait()?;
                Err(error.into())
            }
        }
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        if let Err(error) = pidfd_send_signal(&self.0, Signal::TERM)
            && error != rustix::io::Errno::SRCH
        {
            tracing::warn!(%error, "failed to end an agent's app");
        }
    }
}
