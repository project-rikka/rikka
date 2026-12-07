use std::path::PathBuf;

use rikka_ddc::{Bus, Vcp};

use crate::connector::{Connector, display_buses};
use crate::edid::{monitor_name, same_monitor};
use crate::error::Result;
use crate::state::{Control, Display};

#[derive(Debug)]
pub(crate) struct External {
    edid: Vec<u8>,
    bus: Bus,
    maximum: u16,
    display: Display,
}

impl External {
    pub(crate) fn probe<'a>(connectors: impl IntoIterator<Item = &'a Connector>) -> Vec<External> {
        let mut unclaimed: Option<Vec<PathBuf>> = None;
        connectors
            .into_iter()
            .filter(|connector| !connector.is_internal())
            .filter_map(|connector| {
                let path = match &connector.ddc {
                    Some(path) => path.clone(),
                    None => {
                        matching_bus(unclaimed.get_or_insert_with(display_buses), &connector.edid)?
                    }
                };
                open(connector, path)
            })
            .collect()
    }

    pub(crate) fn id(&self) -> &str {
        &self.display.id
    }

    pub(crate) fn display(&self) -> Display {
        self.display.clone()
    }

    pub(crate) fn is_on(&self, connector: &Connector) -> bool {
        self.display.id == connector.id && self.edid == connector.edid
    }

    pub(crate) fn set(&mut self, level: f32) -> Result<()> {
        let level = level.clamp(0.0, 1.0);
        let value = (level * f32::from(self.maximum)).round() as u16;
        self.bus.write(Vcp::LUMINANCE, value)?;
        self.display.level = level;
        Ok(())
    }
}

fn open(connector: &Connector, path: PathBuf) -> Option<External> {
    let mut bus = Bus::open(path)
        .inspect_err(|error| tracing::debug!(%error, connector = connector.id, "no ddc bus"))
        .ok()?;
    let reading = bus
        .read(Vcp::LUMINANCE)
        .inspect_err(
            |error| tracing::debug!(%error, connector = connector.id, "display answers no ddc/ci"),
        )
        .ok()
        .filter(|reading| reading.maximum > 0)?;
    tracing::debug!(connector = connector.id, bus = %bus.path().display(), "ddc/ci display");
    Some(External {
        edid: connector.edid.clone(),
        bus,
        maximum: reading.maximum,
        display: Display {
            id: connector.id.clone(),
            connector: connector.name.clone(),
            name: monitor_name(&connector.edid),
            control: Control::Ddc,
            level: reading.fraction(),
        },
    })
}

fn matching_bus(buses: &mut Vec<PathBuf>, edid: &[u8]) -> Option<PathBuf> {
    let found = buses.iter().position(|path| {
        Bus::open(path.clone())
            .and_then(|mut bus| bus.edid())
            .is_ok_and(|read| same_monitor(&read, edid))
    })?;
    Some(buses.remove(found))
}
