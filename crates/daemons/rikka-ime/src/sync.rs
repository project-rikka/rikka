use std::sync::mpsc::{self, Receiver, Sender};

use rikka_bus::Watch;
use zbus::blocking::Connection;
use zbus::blocking::fdo::DBusProxy;
use zbus::names::BusName;

use crate::changes;
use crate::error::{Error, Result};
use crate::fcitx::Fcitx;
use crate::names;
use crate::source::InputSource;

const THREAD: &str = "rikka-ime-sources";

type Adopted = Box<dyn Fn(Vec<InputSource>) + Send>;

pub struct SourceSync {
    inputs: Sender<Input>,
    _watch: Watch,
}

enum Input {
    Wanted(Vec<InputSource>),
    Changed,
}

struct Mirror {
    wanted: Vec<InputSource>,
    instance: Option<String>,
    held: Vec<InputSource>,
    adopted: Adopted,
}

impl SourceSync {
    pub fn start(
        wanted: Vec<InputSource>,
        adopted: impl Fn(Vec<InputSource>) + Send + 'static,
    ) -> Result<SourceSync> {
        let connection = Connection::session().map_err(Error::bus)?;
        let fcitx = Fcitx::on(&connection)?;
        let bus = DBusProxy::new(&connection).map_err(Error::bus)?;
        let (inputs, received) = mpsc::channel();
        let heard = inputs.clone();
        let watch = changes::signals()
            .each(
                &connection,
                |_| Some(()),
                move |()| heard.send(Input::Changed).is_ok(),
            )
            .map_err(Error::bus)?;
        let mirror = Mirror {
            wanted,
            instance: None,
            held: Vec::new(),
            adopted: Box::new(adopted),
        };
        std::thread::Builder::new()
            .name(THREAD.to_owned())
            .spawn(move || mirror.run(&received, &fcitx, &bus))
            .map_err(Error::Spawn)?;
        if inputs.send(Input::Changed).is_err() {
            tracing::warn!("input source sync ended before its first look at fcitx5");
        }
        Ok(SourceSync {
            inputs,
            _watch: watch,
        })
    }

    pub fn want(&self, sources: Vec<InputSource>) {
        if self.inputs.send(Input::Wanted(sources)).is_err() {
            tracing::warn!("input source sync has ended; fcitx5 keeps its previous sources");
        }
    }
}

impl std::fmt::Debug for SourceSync {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SourceSync").finish_non_exhaustive()
    }
}

impl Mirror {
    fn run(mut self, received: &Receiver<Input>, fcitx: &Fcitx, bus: &DBusProxy<'_>) {
        while let Ok(first) = received.recv() {
            let mut rewanted = false;
            for input in std::iter::once(first).chain(received.try_iter()) {
                if let Input::Wanted(sources) = input {
                    rewanted |= sources != self.wanted;
                    self.wanted = sources;
                }
            }
            if let Err(error) = self.reconcile(fcitx, bus, rewanted) {
                tracing::warn!("failed to sync input sources with fcitx5: {error}");
            }
        }
    }

    fn reconcile(&mut self, fcitx: &Fcitx, bus: &DBusProxy<'_>, rewanted: bool) -> Result<()> {
        let Some(instance) = owner(bus) else {
            self.instance = None;
            return Ok(());
        };
        let engines = fcitx.engines()?;
        let group = fcitx.group()?;
        let current = group.sources();

        if rewanted || self.instance.as_ref() != Some(&instance) {
            let target = group.with_sources(&self.wanted, &engines);
            if target.members.is_empty() {
                return Ok(());
            }
            let held = target.sources();
            if held != current {
                fcitx.set_group(&target)?;
            }
            self.instance = Some(instance);
            self.held = held;
            return Ok(());
        }

        if current == self.held {
            return Ok(());
        }
        let kept = group.sources_keeping(&self.wanted, &engines);
        self.held = current;
        if !kept.is_empty() && kept != self.wanted {
            tracing::info!("adopted input sources changed in fcitx5");
            self.wanted.clone_from(&kept);
            (self.adopted)(kept);
        }
        Ok(())
    }
}

fn owner(bus: &DBusProxy<'_>) -> Option<String> {
    let name = BusName::try_from(names::FCITX).ok()?;
    bus.get_name_owner(name).ok().map(|owner| owner.to_string())
}
