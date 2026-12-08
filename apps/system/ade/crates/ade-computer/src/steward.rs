use std::path::PathBuf;
use std::sync::Arc;

use rikka_capture::Screen;
use rikka_worker::{EventFd, EventNotifier, event_fd};
use rustix::event::{PollFd, PollFlags, poll};
use rustix::io::Errno;

use crate::bus::MachineBus;
use crate::display::Display;
use crate::error::{Error, Result, capture};
use crate::session::Session;
use crate::sockets::Sockets;

pub(crate) enum Duty {
    Listen,
    Boot { display: Display, boot: u64 },
    Watch { socket: PathBuf, boot: u64 },
}

pub(crate) trait Stewarded: Send + 'static {
    fn duty(&self) -> Option<Duty>;

    fn activate(&self);

    fn booted(&self, boot: u64, started: Result<Session>);

    fn observe(&self, boot: u64, windows: bool);

    fn lose(&self, boot: u64);

    fn retire(&self, reason: String);
}

#[derive(Debug)]
pub(crate) struct Steward {
    alarm: EventNotifier,
}

impl Steward {
    pub(crate) fn start(
        sockets: Arc<Sockets>,
        bus: Arc<MachineBus>,
        stewarded: impl Stewarded,
    ) -> Result<Steward> {
        let (alarm, wake) = event_fd()?;
        std::thread::Builder::new()
            .name("rikka-computer".into())
            .spawn(move || run(&sockets, &bus, &wake, &stewarded))
            .map_err(Error::Spawn)?;
        Ok(Steward { alarm })
    }

    pub(crate) fn wake(&self) {
        if let Err(error) = self.alarm.notify() {
            tracing::warn!(%error, "failed to wake the machine's steward");
        }
    }
}

impl Drop for Steward {
    fn drop(&mut self) {
        self.wake();
    }
}

struct Watched {
    boot: u64,
    screen: Screen,
}

fn run(sockets: &Sockets, bus: &MachineBus, wake: &EventFd, stewarded: &impl Stewarded) {
    let mut watched: Option<Watched> = None;
    while let Some(duty) = stewarded.duty() {
        match duty {
            Duty::Listen => {
                watched = None;
                match listen(sockets, wake) {
                    Ok(true) => stewarded.activate(),
                    Ok(false) => {}
                    Err(error) => {
                        tracing::warn!(%error, "the machine stopped listening for programs");
                        stewarded.retire(format!("stopped listening for programs: {error}"));
                        return;
                    }
                }
            }
            Duty::Boot { display, boot } => {
                watched = None;
                let started = Session::start(display, sockets, bus);
                if started.is_err() {
                    sockets.refuse_waiting();
                }
                stewarded.booted(boot, started);
            }
            Duty::Watch { socket, boot } => {
                if watched.as_ref().is_none_or(|watched| watched.boot != boot) {
                    watched = match Screen::connect_to(&socket).map_err(capture) {
                        Ok(screen) => Some(Watched { boot, screen }),
                        Err(error) => {
                            tracing::warn!(%error, "lost the machine's screen");
                            stewarded.lose(boot);
                            continue;
                        }
                    };
                }
                let Some(Watched { screen, .. }) = watched.as_mut() else {
                    continue;
                };
                stewarded.observe(boot, !screen.windows().is_empty());
                let turned = screen.dispatch_with(|fd| wake.wait_readable(fd, None));
                wake.drain();
                if let Err(error) = turned {
                    tracing::debug!(%error, "the machine's screen closed");
                    watched = None;
                    stewarded.lose(boot);
                }
            }
        }
    }
}

fn listen(sockets: &Sockets, wake: &EventFd) -> std::io::Result<bool> {
    let listening = sockets.listening();
    let mut polled: Vec<PollFd<'_>> = listening
        .iter()
        .map(|socket| PollFd::from_borrowed_fd(*socket, PollFlags::IN))
        .chain(std::iter::once(PollFd::new(wake, PollFlags::IN)))
        .collect();
    loop {
        match poll(&mut polled, None) {
            Ok(_) => break,
            Err(Errno::INTR) => {}
            Err(error) => return Err(error.into()),
        }
    }
    wake.drain();
    Ok(polled[..listening.len()]
        .iter()
        .any(|socket| !socket.revents().is_empty()))
}
