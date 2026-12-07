use std::io;
use std::os::fd::AsFd;
use std::time::SystemTime;

use jiff::Timestamp;
use rikka_compositor_reactor::{Interest, Reactor, Token};
use rikka_worker::{Expiry, WallAlarm};

use crate::state::Compositor;

#[derive(Debug)]
pub(super) struct ClockWatch {
    alarm: WallAlarm,
    token: Token,
    reactor: Reactor<Compositor>,
}

impl ClockWatch {
    pub(super) fn new(
        reactor: &Reactor<Compositor>,
        mut rang: impl FnMut(&mut Compositor) + 'static,
    ) -> io::Result<Self> {
        let alarm = WallAlarm::new()?;
        let token = reactor.watch(alarm.as_fd(), Interest::READABLE, move |compositor, _| {
            rang(compositor);
        })?;
        Ok(Self {
            alarm,
            token,
            reactor: reactor.clone(),
        })
    }

    pub(super) fn set(&self, at: Option<Timestamp>) {
        let set = match at {
            Some(at) => self.alarm.arm(SystemTime::from(at)),
            None => self.alarm.disarm(),
        };
        if let Err(error) = set {
            tracing::warn!("failed to set the night light alarm: {error}");
        }
    }

    pub(super) fn acknowledge(&self) {
        match self.alarm.read() {
            Ok(Some(Expiry::ClockChanged)) => tracing::debug!("the wall clock was set"),
            Ok(Some(Expiry::Elapsed) | None) => {}
            Err(error) => tracing::warn!("failed to read the night light alarm: {error}"),
        }
    }
}

impl Drop for ClockWatch {
    fn drop(&mut self) {
        self.reactor.remove(self.token);
    }
}
