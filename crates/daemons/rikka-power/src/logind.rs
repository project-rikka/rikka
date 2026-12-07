use zbus::blocking::Connection;

use crate::action::{Action, PowerCapabilities, permits};
use crate::error::{Error, Result};
use crate::event::Event;
use crate::request::Request;
use crate::state::State;
use std::convert::Infallible;

use rikka_bus::login::ManagerProxy;
use rikka_bus::{DaemonError, EventSink, Handler, Notifier, StartError};

pub(crate) struct Logind {
    manager: ManagerProxy<'static>,
}

impl Handler for Logind {
    type Config = ();
    type Request = Request;
    type Notice = Infallible;
    type Event = Event;
    type State = State;

    const THREAD_NAME: &'static str = "rikka-logind";
    const UNAVAILABLE: &'static str = "this desktop cannot reach logind";

    fn open(
        (): (),
        _stirs: Notifier<Logind>,
        report: &EventSink<Event>,
    ) -> Result<Logind, StartError> {
        let logind = open()?;
        report.emit(Event::Started(logind.capabilities()));
        Ok(logind)
    }

    fn handle_request(&mut self, request: Request, report: &EventSink<Event>) {
        match request {
            Request::Ask(action) => report.emit(Event::Answered {
                action,
                error: failure(self.ask(action)),
            }),
        }
    }

    fn handle_notice(&mut self, stir: Infallible, _report: &EventSink<Event>) {
        match stir {}
    }
}

impl Logind {
    fn capabilities(&self) -> PowerCapabilities {
        let mut capabilities = PowerCapabilities::default();
        for action in Action::ALL {
            let answer = match action {
                Action::PowerOff => self.manager.can_power_off(),
                Action::Reboot => self.manager.can_reboot(),
                Action::Suspend => self.manager.can_suspend(),
            };
            match answer {
                Ok(answer) => capabilities.allow(action, permits(&answer)),
                Err(error) => {
                    tracing::debug!("failed to query logind for {action:?}: {error}");
                }
            }
        }
        match self.manager.can_hibernate() {
            Ok(answer) => capabilities.allow_hibernate(permits(&answer)),
            Err(error) => tracing::debug!("failed to query logind for hibernation: {error}"),
        }
        capabilities
    }

    fn ask(&self, action: Action) -> Result<()> {
        match action {
            Action::PowerOff => self.manager.power_off(true),
            Action::Reboot => self.manager.reboot(true),
            Action::Suspend => self.manager.suspend(true),
        }?;
        Ok(())
    }
}

fn open() -> Result<Logind> {
    let connection = Connection::system().map_err(Error::unreachable)?;
    let manager = ManagerProxy::new(&connection).map_err(Error::unreachable)?;
    Ok(Logind { manager })
}

fn failure(done: Result<()>) -> Option<String> {
    done.err().map(|error| {
        tracing::warn!("logind: {error}");
        error.to_string()
    })
}
