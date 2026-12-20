use std::convert::Infallible;
use std::os::fd::OwnedFd;

use rikka_bus::login::ManagerProxy;
use rikka_bus::{EventSink, Handler, Notifier, Service, StartError};
use zbus::Connection;

use crate::holders::{BLOCK, IDLE, LID};

#[derive(Debug)]
pub struct StayAwake(Service<Keeping>);

impl StayAwake {
    pub fn start(who: impl Into<String>, why: impl Into<String>) -> Result<StayAwake, StartError> {
        let reason = Reason {
            who: who.into(),
            why: why.into(),
        };
        Service::start(reason, EventSink::new(|()| {}), |error| {
            tracing::warn!("cannot keep the computer awake: {error}");
        })
        .map(StayAwake)
    }

    pub fn hold(&self, awake: bool) {
        self.0.send(awake);
    }
}

pub(crate) struct Reason {
    who: String,
    why: String,
}

pub(crate) struct Keeping {
    manager: ManagerProxy<'static>,
    reason: Reason,
    held: Option<OwnedFd>,
}

impl Handler for Keeping {
    type Config = Reason;
    type Request = bool;
    type Notice = Infallible;
    type Event = ();
    type State = ();

    const THREAD_NAME: &'static str = "rikka-awake";
    const UNAVAILABLE: &'static str = "this session cannot keep the computer awake";

    fn open(
        reason: Reason,
        _notifier: Notifier<Keeping>,
        _events: &EventSink<()>,
    ) -> Result<Keeping, StartError> {
        let connection = zbus::block_on(Connection::system())?;
        let manager = zbus::block_on(ManagerProxy::new(&connection))?;
        Ok(Keeping {
            manager,
            reason,
            held: None,
        })
    }

    fn handle_request(&mut self, awake: bool, _events: &EventSink<()>) {
        match (awake, self.held.is_some()) {
            (true, false) => {
                self.held = zbus::block_on(self.manager.inhibit(
                    &format!("{LID}:{IDLE}"),
                    &self.reason.who,
                    &self.reason.why,
                    BLOCK,
                ))
                .map(OwnedFd::from)
                .inspect_err(|error| tracing::warn!("failed to keep the computer awake: {error}"))
                .ok();
            }
            (false, true) => self.held = None,
            _ => {}
        }
    }

    fn handle_notice(&mut self, notice: Infallible, _events: &EventSink<()>) {
        match notice {}
    }

    fn replaces(_pending: &bool, _next: &bool) -> bool {
        true
    }
}
