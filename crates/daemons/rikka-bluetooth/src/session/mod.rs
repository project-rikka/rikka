mod act;
mod discovery;
mod proxies;
mod read;

use std::sync::Arc;

use zbus::Connection;
use zbus::ObjectPath;
use zbus::connection::Builder;

use crate::adapter::AdapterId;
use crate::agent::{self, Agent, Prompts};
use crate::event::Event;
use crate::request::{Action, Request};
use crate::session::discovery::{Discovery, Step};
use crate::session::proxies::AgentManagerProxy;
use crate::state::State;
use rikka_bus::{EventSink, Handler, ManagedObjects, Notifier, ObjectChanges, StartError, Watch};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Agency {
    Answers,
    Watches,
}

pub(crate) struct Kit {
    pub(crate) agency: Agency,
    pub(crate) prompts: Arc<Prompts>,
}

pub(crate) struct Bluez {
    connection: Connection,
    objects: ManagedObjects,
    owner: Option<String>,
    discovery: Discovery,
    agency: Agency,
    agent_offered: bool,
    prompts: Arc<Prompts>,
    _watch: Watch,
}

impl Handler for Bluez {
    type Config = Kit;
    type Request = Request;
    type Notice = ObjectChanges;
    type Event = Event;
    type State = State;

    const THREAD_NAME: &'static str = "rikka-bluez";
    const UNAVAILABLE: &'static str = "this machine has no Bluetooth";

    fn open(
        kit: Kit,
        notifier: Notifier<Bluez>,
        report: &EventSink<Event>,
    ) -> Result<Bluez, StartError> {
        let connection = serve(Arc::clone(&kit.prompts))?;
        let watch = ManagedObjects::watch(
            &connection,
            proxies::SERVICE,
            proxies::ROOT,
            move |changes| notifier.notify(changes),
        )?;
        let objects = ManagedObjects::read(&connection, proxies::SERVICE, proxies::ROOT)?;
        report.emit(Event::Changed(Box::new(read::snapshot(&objects))));
        let mut bluez = Bluez {
            connection,
            owner: objects.owner().map(str::to_owned),
            objects,
            discovery: Discovery::default(),
            agency: kit.agency,
            agent_offered: false,
            prompts: kit.prompts,
            _watch: watch,
        };
        bluez.offer_agent();
        Ok(bluez)
    }

    fn handle_request(&mut self, request: Request, report: &EventSink<Event>) {
        match request {
            Request::Scan(adapter, on) => self.discover(adapter, on, report),
            request if request.is_slow() => self.wait_on(request, report),
            request => {
                let (action, device) = (request.action(), request.device().cloned());
                let error = act::perform(&self.connection, request)
                    .err()
                    .map(|error| error.to_string());
                report.emit(Event::Answered {
                    action,
                    device,
                    error,
                });
            }
        }
    }

    fn handle_notice(&mut self, changes: ObjectChanges, report: &EventSink<Event>) {
        match self.objects.follow(&self.connection, changes) {
            Ok(true) => {
                self.follow_owner();
                self.offer_agent();
                let snapshot = read::snapshot(&self.objects);
                let steps = self.discovery.plan(&snapshot);
                for error in self.take(steps) {
                    report.emit(Event::Answered {
                        action: Action::Scan,
                        device: None,
                        error: Some(error),
                    });
                }
                report.emit(Event::Changed(Box::new(snapshot)));
            }
            Ok(false) => {}
            Err(error) => tracing::debug!("failed to follow BlueZ: {error}"),
        }
    }
}

impl Bluez {
    fn follow_owner(&mut self) {
        if self.objects.owner() == self.owner.as_deref() {
            return;
        }
        self.owner = self.objects.owner().map(str::to_owned);
        self.agent_offered = false;
        self.discovery.forget_sessions();
    }

    fn offer_agent(&mut self) {
        let manager = self
            .objects
            .get(proxies::AGENT_MANAGER_PATH, proxies::AGENT_MANAGER)
            .is_some();
        if self.agency == Agency::Answers
            && manager
            && !self.agent_offered
            && let Err(error) = register(&self.connection)
        {
            tracing::warn!("failed to register BlueZ agent: {error}");
        }
        self.agent_offered = manager;
    }

    fn discover(&mut self, adapter: AdapterId, on: bool, report: &EventSink<Event>) {
        let steps = match on {
            true => self.discovery.want(adapter, &read::snapshot(&self.objects)),
            false => self.discovery.release(&adapter).into_iter().collect(),
        };
        report.emit(Event::Answered {
            action: Action::Scan,
            device: None,
            error: self.take(steps).into_iter().next(),
        });
    }

    fn take(&mut self, steps: Vec<Step>) -> Vec<String> {
        steps
            .into_iter()
            .filter_map(|step| {
                let error = act::discover(&self.connection, &step).err()?;
                self.discovery.fail(step.adapter());
                Some(error.to_string())
            })
            .collect()
    }

    fn wait_on(&self, request: Request, report: &EventSink<Event>) {
        let (action, device) = (request.action(), request.device().cloned());
        let prompts = Arc::clone(&self.prompts);
        let answering = report.clone();
        let connection = self.connection.clone();
        let started = std::thread::Builder::new()
            .name("rikka-bluez-wait".to_owned())
            .spawn(move || {
                let error = act::perform(&connection, request)
                    .err()
                    .map(|error| error.to_string());
                prompts.withdraw();
                answering.emit(Event::Answered {
                    action,
                    device,
                    error,
                });
            });
        if let Err(error) = started {
            report.emit(Event::Answered {
                action,
                device: None,
                error: Some(error.to_string()),
            });
        }
    }
}

fn serve(prompts: Arc<Prompts>) -> zbus::Result<Connection> {
    zbus::block_on(
        Builder::system()
            .serve_at(agent::PATH, Agent::new(prompts))
            .build(),
    )
}

fn register(connection: &Connection) -> zbus::Result<()> {
    let path = ObjectPath::try_from(agent::PATH)?;
    let manager = zbus::block_on(AgentManagerProxy::new(connection))?;
    zbus::block_on(manager.register_agent(&path, agent::CAPABILITY))?;
    zbus::block_on(manager.request_default_agent(&path))
}
