use std::collections::HashMap;

use zbus::{Connection, Message, OwnedVariant};

use crate::action::{Action, PowerCapabilities, permits};
use crate::error::{Error, Result};
use crate::event::Event;
use crate::holders::{self, Holder};
use crate::request::Request;
use crate::state::State;

use rikka_bus::login::ManagerProxy;
use rikka_bus::{DaemonError, EventSink, Handler, Notifier, Rule, Signals, StartError, Watch};

const LOGIND: &str = "org.freedesktop.login1";
const MANAGER: &str = "org.freedesktop.login1.Manager";
const MANAGER_PATH: &str = "/org/freedesktop/login1";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const PROPERTIES_CHANGED: &str = "PropertiesChanged";
const BLOCK_INHIBITED: &str = "BlockInhibited";

pub(crate) struct Logind {
    manager: ManagerProxy<'static>,
    _watch: Option<Watch>,
}

impl Handler for Logind {
    type Config = ();
    type Request = Request;
    type Notice = ();
    type Event = Event;
    type State = State;

    const THREAD_NAME: &'static str = "rikka-logind";
    const UNAVAILABLE: &'static str = "this desktop cannot reach logind";

    fn open(
        (): (),
        stirs: Notifier<Logind>,
        report: &EventSink<Event>,
    ) -> Result<Logind, StartError> {
        let logind = open(stirs)?;
        report.emit(Event::Started(logind.capabilities()));
        report.emit(Event::Held(logind.holders()));
        Ok(logind)
    }

    fn handle_request(&mut self, request: Request, report: &EventSink<Event>) {
        match request {
            Request::Ask(action) => report.emit(Event::Answered {
                action,
                error: failure(self.ask(action)),
            }),
            Request::SuspendUnheld => {
                let holders = self.holders();
                let held = holders.iter().any(|holder| holder.idle);
                report.emit(Event::Held(holders));
                if !held {
                    report.emit(Event::Answered {
                        action: Action::Suspend,
                        error: failure(self.ask(Action::Suspend)),
                    });
                }
            }
        }
    }

    fn handle_notice(&mut self, (): (), report: &EventSink<Event>) {
        report.emit(Event::Held(self.holders()));
    }
}

impl Logind {
    fn capabilities(&self) -> PowerCapabilities {
        let mut capabilities = PowerCapabilities::default();
        for action in Action::ALL {
            let answer = match action {
                Action::PowerOff => zbus::block_on(self.manager.can_power_off()),
                Action::Reboot => zbus::block_on(self.manager.can_reboot()),
                Action::Suspend => zbus::block_on(self.manager.can_suspend()),
            };
            match answer {
                Ok(answer) => capabilities.allow(action, permits(&answer)),
                Err(error) => {
                    tracing::debug!("failed to query logind for {action:?}: {error}");
                }
            }
        }
        match zbus::block_on(self.manager.can_hibernate()) {
            Ok(answer) => capabilities.allow_hibernate(permits(&answer)),
            Err(error) => tracing::debug!("failed to query logind for hibernation: {error}"),
        }
        capabilities
    }

    fn holders(&self) -> Vec<Holder> {
        zbus::block_on(self.manager.list_inhibitors())
            .map(holders::holders_of)
            .inspect_err(|error| tracing::debug!("failed to list logind inhibitors: {error}"))
            .unwrap_or_default()
    }

    fn ask(&self, action: Action) -> Result<()> {
        match action {
            Action::PowerOff => zbus::block_on(self.manager.power_off(true)),
            Action::Reboot => zbus::block_on(self.manager.reboot(true)),
            Action::Suspend => zbus::block_on(self.manager.suspend(true)),
        }?;
        Ok(())
    }
}

fn open(stirs: Notifier<Logind>) -> Result<Logind> {
    let connection = zbus::block_on(Connection::system()).map_err(Error::unreachable)?;
    let manager = zbus::block_on(ManagerProxy::new(&connection)).map_err(Error::unreachable)?;
    let watch = Signals::new()
        .rule(
            Rule::new()
                .sender(LOGIND)
                .interface(PROPERTIES)
                .path(MANAGER_PATH)
                .member(PROPERTIES_CHANGED)
                .arg(0, MANAGER),
        )
        .each(&connection, changed, move |()| stirs.notify(()))
        .inspect_err(|error| tracing::warn!("cannot follow logind's inhibitors: {error}"))
        .ok();
    Ok(Logind {
        manager,
        _watch: watch,
    })
}

fn changed(message: &Message) -> Option<()> {
    let (_, changed, invalidated) = message
        .body()
        .deserialize::<(String, HashMap<String, OwnedVariant>, Vec<String>)>()
        .inspect_err(|error| tracing::debug!("invalid logind PropertiesChanged: {error}"))
        .ok()?;
    let inhibitors = changed.contains_key(BLOCK_INHIBITED)
        || invalidated.iter().any(|name| name == BLOCK_INHIBITED);
    inhibitors.then_some(())
}

fn failure(done: Result<()>) -> Option<String> {
    done.err().map(|error| {
        tracing::warn!("logind: {error}");
        error.to_string()
    })
}
