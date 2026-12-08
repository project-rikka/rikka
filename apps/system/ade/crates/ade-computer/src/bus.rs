use std::os::fd::{AsFd as _, BorrowedFd};
use std::sync::Arc;

use rikka_private_bus::PrivateBus;
use rikka_sync::{Condvar, Mutex};
use rikka_worker::{EventFd, EventNotifier, event_fd};
use rustix::event::{PollFd, PollFlags, poll};
use rustix::io::Errno;

use crate::error::{Error, Result};
use crate::programs;
use crate::sockets::{Sockets, refuse_waiting};

#[derive(Debug)]
pub(crate) struct MachineBus {
    shared: Arc<Shared>,
    alarm: EventNotifier,
}

#[derive(Debug, Default)]
struct Shared {
    control: Mutex<Control>,
    changed: Condvar,
}

#[derive(Debug, Default)]
struct Control {
    wanted: bool,
    phase: Phase,
    attempts: u64,
    resets_asked: u64,
    resets_done: u64,
    closed: bool,
}

#[derive(Debug, Default)]
enum Phase {
    #[default]
    Idle,
    Serving,
    Failed(String),
}

impl Control {
    fn is_resetting(&self) -> bool {
        self.resets_done < self.resets_asked
    }
}

impl MachineBus {
    pub(crate) fn start(sockets: Arc<Sockets>) -> Result<MachineBus> {
        let (alarm, wake) = event_fd()?;
        let shared = Arc::new(Shared::default());
        let served = Arc::clone(&shared);
        std::thread::Builder::new()
            .name("rikka-computer-bus".into())
            .spawn(move || serve(&sockets, &served, &wake))
            .map_err(Error::Spawn)?;
        Ok(MachineBus { shared, alarm })
    }

    pub(crate) fn ensure(&self) -> Result<()> {
        let mut control = self.shared.control.lock();
        let mut seen = control.attempts;
        loop {
            if control.closed {
                return Err(Error::Stopped);
            }
            if !control.is_resetting() {
                match &control.phase {
                    Phase::Serving => return Ok(()),
                    Phase::Failed(failure) if control.attempts != seen => {
                        return Err(Error::Bus(failure.clone()));
                    }
                    Phase::Idle | Phase::Failed(_) => {}
                }
                if control.attempts != seen {
                    seen = control.attempts;
                    continue;
                }
                control.wanted = true;
                self.wake();
            }
            control = self.shared.changed.wait(control);
        }
    }

    pub(crate) fn reset(&self) {
        self.shared.control.lock().resets_asked += 1;
        self.wake();
    }

    pub(crate) fn wait_for_resets(&self) {
        let mut control = self.shared.control.lock();
        let asked = control.resets_asked;
        while control.resets_done < asked && !control.closed {
            control = self.shared.changed.wait(control);
        }
    }

    fn wake(&self) {
        if let Err(error) = self.alarm.notify() {
            tracing::warn!(%error, "failed to wake the machine's bus");
        }
    }
}

impl Drop for MachineBus {
    fn drop(&mut self) {
        self.shared.control.lock().closed = true;
        self.wake();
    }
}

impl Shared {
    fn settle(&self, change: impl FnOnce(&mut Control)) {
        let mut control = self.control.lock();
        change(&mut control);
        self.changed.notify_all();
    }
}

fn serve(sockets: &Sockets, shared: &Shared, wake: &EventFd) {
    let mut daemon: Option<PrivateBus> = None;
    loop {
        let (wanted, reset, closed) = {
            let mut control = shared.control.lock();
            (
                std::mem::take(&mut control.wanted),
                control.is_resetting().then_some(control.resets_asked),
                control.closed,
            )
        };
        if closed {
            return;
        }
        if let Some(asked) = reset {
            drop(daemon.take());
            shared.settle(|control| {
                control.phase = Phase::Idle;
                control.resets_done = asked;
            });
        }
        if wanted && daemon.is_none() {
            daemon = start(sockets, shared);
        }
        let watched = match &daemon {
            None => sockets.bus().listener().as_fd(),
            Some(running) => running.as_pidfd(),
        };
        match wait(watched, wake) {
            Ok(false) => {}
            Ok(true) => match daemon.take() {
                Some(ended) => {
                    tracing::warn!("the machine's bus stopped; the next program starts it again");
                    drop(ended);
                    shared.settle(|control| control.phase = Phase::Idle);
                }
                None => daemon = start(sockets, shared),
            },
            Err(error) => {
                tracing::warn!(%error, "the machine's bus stopped listening");
                drop(daemon.take());
                shared.settle(|control| {
                    control.phase = Phase::Idle;
                    control.closed = true;
                });
                return;
            }
        }
    }
}

fn start(sockets: &Sockets, shared: &Shared) -> Option<PrivateBus> {
    let bus = PrivateBus::builder(sockets.folder());
    let started = match programs::prefix() {
        Some(prefix) => bus.programs(prefix),
        None => bus,
    }
    .serve(sockets.bus());
    shared.settle(|control| {
        control.attempts += 1;
        control.phase = match &started {
            Ok(_) => Phase::Serving,
            Err(error) => Phase::Failed(error.to_string()),
        };
    });
    match started {
        Ok(bus) => Some(bus),
        Err(error) => {
            tracing::warn!(%error, "the machine's bus failed to start");
            refuse_waiting(sockets.bus().listener().as_fd());
            None
        }
    }
}

fn wait(watched: BorrowedFd<'_>, wake: &EventFd) -> std::io::Result<bool> {
    let mut polled = [
        PollFd::from_borrowed_fd(watched, PollFlags::IN),
        PollFd::new(wake, PollFlags::IN),
    ];
    loop {
        match poll(&mut polled, None) {
            Ok(_) => break,
            Err(Errno::INTR) => {}
            Err(error) => return Err(error.into()),
        }
    }
    wake.drain();
    Ok(!polled[0].revents().is_empty())
}
