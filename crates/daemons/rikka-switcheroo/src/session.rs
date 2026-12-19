use std::collections::HashMap;
use std::convert::Infallible;

use rikka_bus::{EventSink, Handler, Notifier, Properties, Rule, Signals, StartError, Watch};
use zbus::{Connection, OwnedVariant};

use crate::gpu::{Gpu, State};

const SERVICE: &str = "net.hadess.SwitcherooControl";
const PATH: &str = "/net/hadess/SwitcherooControl";
const INTERFACE: &str = "net.hadess.SwitcherooControl";
const BUS: &str = "org.freedesktop.DBus";

pub(crate) struct Daemon {
    connection: Connection,
    _signals: Option<Watch>,
}

impl Handler for Daemon {
    type Config = ();
    type Request = Infallible;
    type Notice = ();
    type Event = State;
    type State = State;

    const THREAD_NAME: &'static str = "rikka-switcheroo";
    const UNAVAILABLE: &'static str = "switcheroo-control is not running";

    fn open(
        (): (),
        notifier: Notifier<Daemon>,
        report: &EventSink<State>,
    ) -> Result<Daemon, StartError> {
        let connection = zbus::block_on(Connection::system())?;
        let signals = watch(&connection, notifier)
            .inspect_err(|error| tracing::warn!("failed to watch switcheroo-control: {error}"))
            .ok();
        report.emit(read(&connection)?);
        Ok(Daemon {
            connection,
            _signals: signals,
        })
    }

    fn handle_request(&mut self, request: Infallible, _: &EventSink<State>) {
        match request {}
    }

    fn handle_notice(&mut self, (): (), report: &EventSink<State>) {
        let state = read(&self.connection)
            .inspect_err(|error| tracing::debug!("switcheroo-control is not responding: {error}"))
            .unwrap_or_default();
        report.emit(state);
    }
}

pub(crate) fn read_once() -> State {
    zbus::block_on(Connection::system())
        .and_then(|connection| read(&connection))
        .inspect_err(|error| tracing::debug!("switcheroo-control is not responding: {error}"))
        .unwrap_or_default()
}

fn read(connection: &Connection) -> zbus::Result<State> {
    let read = Properties::read(connection, SERVICE, PATH, INTERFACE)?;
    Ok(State {
        has_dual_gpu: read.boolean("HasDualGpu").unwrap_or(false),
        gpus: read
            .value::<Vec<HashMap<String, OwnedVariant>>>("GPUs")
            .unwrap_or_default()
            .into_iter()
            .map(|entry| gpu(&Properties::from(entry)))
            .collect(),
    })
}

fn gpu(entry: &Properties) -> Gpu {
    let words = entry.strings("Environment").unwrap_or_default();
    Gpu {
        name: entry.string("Name").unwrap_or_default(),
        environment: words
            .as_chunks::<2>()
            .0
            .iter()
            .map(|[name, value]| (name.clone(), value.clone()))
            .collect(),
        is_default: entry.boolean("Default").unwrap_or(false),
        is_discrete: entry.boolean("Discrete").unwrap_or(false),
    }
}

fn watch(connection: &Connection, notifier: Notifier<Daemon>) -> zbus::Result<Watch> {
    Signals::new()
        .rule(Rule::new().sender(SERVICE).path(PATH))
        .rule(
            Rule::new()
                .sender(BUS)
                .interface(BUS)
                .member("NameOwnerChanged")
                .arg(0, SERVICE),
        )
        .listen(connection, |_| Some(()), move |()| notifier.notify(()))
}
