use std::fs;
use std::path::{Path, PathBuf};

const DRM_CLASS: &str = "/sys/class/drm";
const I2C_CLASS: &str = "/sys/class/i2c-dev";
const DEVICES: &str = "/dev";
const CONNECTED: &str = "connected";
const DISPLAY_CLASS: &str = "0x03";
const INTERNAL: [&str; 3] = ["eDP-", "LVDS-", "DSI-"];

#[derive(Clone, Debug)]
pub(crate) struct Connector {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) edid: Vec<u8>,
    pub(crate) ddc: Option<PathBuf>,
}

impl Connector {
    pub(crate) fn is_internal(&self) -> bool {
        INTERNAL.iter().any(|prefix| self.name.starts_with(prefix))
    }
}

pub(crate) fn connected() -> Vec<Connector> {
    let Ok(entries) = fs::read_dir(DRM_CLASS) else {
        return Vec::new();
    };
    let mut connectors: Vec<Connector> = entries
        .flatten()
        .filter_map(|entry| read(&entry.path()))
        .collect();
    connectors.sort_by(|left, right| left.id.cmp(&right.id));
    connectors
}

pub(crate) fn display_buses() -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(I2C_CLASS) else {
        return Vec::new();
    };
    let mut buses: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| {
            fs::canonicalize(entry.path().join("device"))
                .is_ok_and(|device| on_display_adapter(&device))
        })
        .map(|entry| Path::new(DEVICES).join(entry.file_name()))
        .collect();
    buses.sort();
    buses
}

pub(crate) fn connector_of(device: &Path) -> Option<String> {
    let canonical = fs::canonicalize(device).ok()?;
    canonical
        .ancestors()
        .filter_map(|dir| dir.file_name()?.to_str())
        .find(|name| split(name).is_some())
        .map(str::to_owned)
}

fn read(path: &Path) -> Option<Connector> {
    let id = path.file_name()?.to_str()?.to_owned();
    let (_, name) = split(&id)?;
    let status = fs::read_to_string(path.join("status")).ok()?;
    if status.trim() != CONNECTED {
        return None;
    }
    let ddc = fs::read_link(path.join("ddc"))
        .ok()
        .and_then(|link| Some(Path::new(DEVICES).join(link.file_name()?)));
    Some(Connector {
        name: name.to_owned(),
        edid: fs::read(path.join("edid")).unwrap_or_default(),
        ddc,
        id,
    })
}

fn split(id: &str) -> Option<(&str, &str)> {
    let (card, name) = id.split_once('-')?;
    let number = card.strip_prefix("card")?;
    (!number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit()) && !name.is_empty())
        .then_some((card, name))
}

fn on_display_adapter(device: &Path) -> bool {
    device.ancestors().any(|dir| {
        fs::read_to_string(dir.join("class"))
            .is_ok_and(|class| class.trim().starts_with(DISPLAY_CLASS))
    })
}
