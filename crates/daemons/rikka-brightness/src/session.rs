use zbus::blocking::Connection;

use rikka_bus::login::{ManagerProxy, SessionProxy, current_session, session_proxy};
use rikka_bus::{EventSink, Handler, Notifier, StartError, Watch};

use crate::backlight::Backlight;
use crate::connector::{Connector, connected};
use crate::error::{Error, Result};
use crate::event::Event;
use crate::external::External;
use crate::keyboard::{self, KeyboardLight};
use crate::state::{Action, Display, State};
use crate::watch::{self, Udev, Uevent};

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Request {
    Set { id: String, level: f32 },
    Keyboard(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Notice {
    Probe,
    Uevent(Uevent),
    Keyboard(i32),
}

pub(crate) struct Displays {
    notifier: Notifier<Displays>,
    session: Option<SessionProxy<'static>>,
    backlights: Vec<Backlight>,
    externals: Vec<External>,
    connected: Option<Vec<(String, Vec<u8>)>>,
    keyboard: Option<KeyboardLight>,
    _udev: Option<Udev>,
    _keyboard_signals: Option<Watch>,
}

impl Handler for Displays {
    type Config = ();
    type Request = Request;
    type Notice = Notice;
    type Event = Event;
    type State = State;

    const THREAD_NAME: &'static str = "rikka-brightness";
    const UNAVAILABLE: &'static str = "this desktop cannot reach the system bus";

    fn open(
        (): (),
        notifier: Notifier<Displays>,
        report: &EventSink<Event>,
    ) -> Result<Displays, StartError> {
        let connection = Connection::system()?;
        let session = logind_session(&connection);
        let keyboard = KeyboardLight::found(&connection);
        let keyboard_signals = keyboard.as_ref().and_then(|_| {
            let notifier = notifier.clone();
            keyboard::watch(&connection, move |level| {
                notifier.notify(Notice::Keyboard(level))
            })
            .inspect_err(|error| tracing::warn!(%error, "failed to watch keyboard backlight"))
            .ok()
        });
        let udev = {
            let notifier = notifier.clone();
            watch::watch(move |uevent| notifier.notify(Notice::Uevent(uevent)))
                .inspect_err(|error| tracing::warn!(%error, "failed to watch display uevents"))
                .ok()
        };
        let mut displays = Displays {
            notifier,
            session,
            backlights: Vec::new(),
            externals: Vec::new(),
            connected: None,
            keyboard,
            _udev: udev,
            _keyboard_signals: keyboard_signals,
        };
        displays.find_backlights(&connected());
        report.emit(Event::Displays(displays.shown()));
        report.emit(Event::Keyboard(
            displays.keyboard.as_ref().map(KeyboardLight::shown),
        ));
        displays.notifier.notify(Notice::Probe);
        Ok(displays)
    }

    fn handle_request(&mut self, request: Request, report: &EventSink<Event>) {
        match request {
            Request::Set { id, level } => {
                let error = failure(self.set(&id, level));
                report.emit(Event::Answered {
                    action: Action::Display(id),
                    error,
                });
            }
            Request::Keyboard(level) => {
                let done = match &mut self.keyboard {
                    Some(keyboard) => keyboard.set(level),
                    None => Err(Error::NoKeyboard),
                };
                report.emit(Event::Answered {
                    action: Action::Keyboard,
                    error: failure(done),
                });
            }
        }
    }

    fn handle_notice(&mut self, notice: Notice, report: &EventSink<Event>) {
        match notice {
            Notice::Probe | Notice::Uevent(Uevent::Connectors) => self.rescan(report),
            Notice::Uevent(Uevent::Backlight) => {
                for backlight in &mut self.backlights {
                    if let Some(level) = backlight.moved() {
                        report.emit(Event::Level {
                            id: backlight.id.clone(),
                            level,
                        });
                    }
                }
            }
            Notice::Keyboard(level) => {
                if let Some(keyboard) = self.keyboard.as_mut().and_then(|light| light.heard(level))
                {
                    report.emit(Event::Keyboard(Some(keyboard)));
                }
            }
        }
    }

    fn replaces(pending: &Request, next: &Request) -> bool {
        match (pending, next) {
            (Request::Set { id: held, .. }, Request::Set { id, .. }) => held == id,
            (Request::Keyboard(_), Request::Keyboard(_)) => true,
            _ => false,
        }
    }
}

impl Displays {
    fn find_backlights(&mut self, connectors: &[Connector]) {
        self.backlights = match self.session {
            Some(_) => Backlight::found(connectors),
            None => Vec::new(),
        };
    }

    fn rescan(&mut self, report: &EventSink<Event>) {
        let connectors = connected();
        let signature: Vec<(String, Vec<u8>)> = connectors
            .iter()
            .map(|connector| (connector.id.clone(), connector.edid.clone()))
            .collect();
        if self.connected.as_ref() == Some(&signature) {
            return;
        }
        self.connected = Some(signature);
        self.find_backlights(&connectors);
        self.externals
            .retain(|external| connectors.iter().any(|connector| external.is_on(connector)));
        let unprobed = connectors.iter().filter(|connector| {
            !self
                .externals
                .iter()
                .any(|external| external.is_on(connector))
        });
        let probed = External::probe(unprobed);
        self.externals.extend(probed);
        report.emit(Event::Displays(self.shown()));
    }

    fn shown(&self) -> Vec<Display> {
        self.backlights
            .iter()
            .filter_map(Backlight::display)
            .chain(self.externals.iter().map(External::display))
            .collect()
    }

    fn set(&mut self, id: &str, level: f32) -> Result<()> {
        if let Some(external) = self
            .externals
            .iter_mut()
            .find(|external| external.id() == id)
        {
            return external.set(level);
        }
        let (Some(session), Some(backlight)) = (
            &self.session,
            self.backlights
                .iter_mut()
                .find(|backlight| backlight.id == id),
        ) else {
            return Err(Error::Unknown(id.to_owned()));
        };
        backlight.set(session, level)
    }
}

fn logind_session(connection: &Connection) -> Option<SessionProxy<'static>> {
    let manager = ManagerProxy::new(connection)
        .inspect_err(|error| tracing::debug!(%error, "logind is unreachable"))
        .ok()?;
    let path = current_session(&manager)
        .inspect_err(|error| tracing::debug!(%error, "logind has no session for this process"))
        .ok()?;
    session_proxy(connection, path).ok()
}

fn failure(done: Result<()>) -> Option<String> {
    done.err().map(|error| {
        tracing::warn!("failed to change brightness: {error}");
        error.to_string()
    })
}
