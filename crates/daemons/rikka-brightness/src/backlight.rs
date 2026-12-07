use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use rikka_bus::login::SessionProxy;
use rikka_bus::{Daemon, Fault};

use crate::connector::{Connector, connector_of};
use crate::error::{Error, Result};
use crate::state::{Control, Display};

const SUBSYSTEM: &str = "backlight";
const CLASS: &str = "/sys/class/backlight";

#[derive(Debug)]
pub(crate) struct Backlight {
    pub(crate) id: String,
    connector: String,
    name: String,
    device: PathBuf,
    max: u32,
    written: Option<u32>,
}

impl Backlight {
    pub(crate) fn found(connectors: &[Connector]) -> Vec<Backlight> {
        let Ok(entries) = std::fs::read_dir(CLASS) else {
            return Vec::new();
        };
        let internal = connectors.iter().find(|connector| connector.is_internal());
        let mut best: BTreeMap<String, (u8, Backlight)> = BTreeMap::new();
        for device in entries.flatten().map(|entry| entry.path()) {
            let Some(name) = device.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            let Some(max) = read(&device.join("max_brightness"))
                .ok()
                .filter(|max| *max > 0)
            else {
                continue;
            };
            let (id, connector) = match connector_of(&device) {
                Some(id) => {
                    let connector = connectors
                        .iter()
                        .find(|connector| connector.id == id)
                        .map_or_else(|| id.clone(), |connector| connector.name.clone());
                    (id, connector)
                }
                None => match internal {
                    Some(internal) => (internal.id.clone(), internal.name.clone()),
                    None => (name.to_owned(), name.to_owned()),
                },
            };
            let rank = rank(&device);
            let backlight = Backlight {
                id: id.clone(),
                connector,
                name: name.to_owned(),
                device,
                max,
                written: None,
            };
            match best.get(&id) {
                Some((held, _)) if *held <= rank => {}
                _ => {
                    best.insert(id, (rank, backlight));
                }
            }
        }
        best.into_values().map(|(_, backlight)| backlight).collect()
    }

    pub(crate) fn display(&self) -> Option<Display> {
        let level = self
            .level()
            .inspect_err(|error| tracing::debug!(%error, "failed to read backlight"))
            .ok()?;
        Some(Display {
            id: self.id.clone(),
            connector: self.connector.clone(),
            name: None,
            control: Control::Backlight,
            level,
        })
    }

    pub(crate) fn set(&mut self, session: &SessionProxy<'_>, level: f32) -> Result<()> {
        let raw = steps(level, self.max);
        session
            .set_brightness(SUBSYSTEM, &self.name, raw)
            .map_err(|error| Fault::from_zbus(Daemon::Logind, &error))?;
        self.written = Some(raw);
        Ok(())
    }

    pub(crate) fn moved(&mut self) -> Option<f32> {
        let raw = read(&self.device.join("brightness")).ok()?;
        if self.written == Some(raw) {
            return None;
        }
        self.written = None;
        Some(raw as f32 / self.max as f32)
    }

    fn level(&self) -> Result<f32> {
        Ok(read(&self.device.join("brightness"))? as f32 / self.max as f32)
    }
}

fn steps(level: f32, max: u32) -> u32 {
    let raw = (level.clamp(0.0, 1.0) * max as f32).round() as u32;
    raw.clamp(1, max)
}

fn rank(device: &Path) -> u8 {
    match std::fs::read_to_string(device.join("type"))
        .unwrap_or_default()
        .trim()
    {
        "firmware" => 0,
        "platform" => 1,
        _ => 2,
    }
}

fn read(file: &Path) -> Result<u32> {
    std::fs::read_to_string(file)
        .map_err(|source| Error::Unreadable {
            path: file.to_owned(),
            source,
        })?
        .trim()
        .parse()
        .map_err(|_| Error::Malformed {
            path: file.to_owned(),
        })
}
