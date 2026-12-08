use std::time::Duration;

use installer_sys::Mode;
use rikka_app::prelude::*;
use rikka_network::{
    AccessPoint, Bars, Connectivity, DeviceKind, DeviceState, Network, Security, State,
};

use crate::installer::Installer;

const DEMO_JOIN: Duration = Duration::from_millis(1600);

const DEMO_PASSPHRASE_MINIMUM: usize = 8;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Networks {
    pub(crate) online: bool,
    pub(crate) wired: bool,
    pub(crate) radio: Radio,
    pub(crate) points: Vec<Point>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Connection<'a> {
    Wired,
    Joined(&'a str),
    Online,
    Offline,
}

impl Networks {
    pub(crate) fn connection(&self) -> Connection<'_> {
        match (self.online, self.wired) {
            (false, _) => Connection::Offline,
            (true, true) => Connection::Wired,
            (true, false) => self
                .points
                .iter()
                .find(|point| point.joined)
                .map_or(Connection::Online, |point| Connection::Joined(&point.name)),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Radio {
    #[default]
    Missing,
    Off,
    On,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Point {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) bars: Bars,
    pub(crate) secure: bool,
    pub(crate) saved: bool,
    pub(crate) joined: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Joining {
    Connecting(String),
    Refused { point: String, reason: String },
}

#[derive(Debug)]
pub(crate) struct Link {
    source: Source,
    networks: Networks,
    chosen: Option<String>,
    joining: Option<Joining>,
    passphrase: TextDocument,
}

#[derive(Debug)]
enum Source {
    Idle,
    Live {
        network: Network,
        state: State,
        unavailable: Option<String>,
    },
    Demo,
}

impl Link {
    pub(crate) fn new() -> Link {
        Link {
            source: Source::Idle,
            networks: Networks::default(),
            chosen: None,
            joining: None,
            passphrase: TextDocument::new(""),
        }
    }

    pub(crate) fn start(&mut self, mode: Mode) {
        match mode {
            Mode::Demo => {
                self.source = Source::Demo;
                self.networks = demo_networks(None);
            }
            Mode::Live | Mode::DryRun => {
                let network = Network::start();
                stream(network.changes(), Installer::network_changed);
                stream(
                    network.unavailable_changes(),
                    Installer::network_unavailable,
                );
                self.source = Source::Live {
                    state: network.state(),
                    unavailable: network.unavailable(),
                    network,
                };
                self.refresh();
            }
        }
    }

    pub(crate) fn changed(&mut self, state: State) {
        if let Source::Live { state: kept, .. } = &mut self.source {
            *kept = state;
        }
        self.refresh();
    }

    pub(crate) fn unavailable(&mut self, reason: Option<String>) {
        if let Source::Live { unavailable, .. } = &mut self.source {
            *unavailable = reason;
        }
    }

    fn refresh(&mut self) {
        let Source::Live { state, .. } = &self.source else {
            return;
        };
        self.networks = live_networks(state);
        let refusal = state.error.as_ref().map(|refused| refused.reason.clone());
        self.joining = match (self.joining.take(), refusal) {
            (Some(Joining::Connecting(point)), Some(reason)) => {
                Some(Joining::Refused { point, reason })
            }
            (Some(Joining::Connecting(point)), None) => {
                let joined = self
                    .networks
                    .points
                    .iter()
                    .any(|p| p.id == point && p.joined);
                (!joined).then_some(Joining::Connecting(point))
            }
            (kept, _) => kept,
        };
    }

    pub(crate) fn networks(&self) -> &Networks {
        &self.networks
    }

    pub(crate) fn unavailable_reason(&self) -> Option<&str> {
        match &self.source {
            Source::Live { unavailable, .. } => unavailable.as_deref(),
            Source::Idle | Source::Demo => None,
        }
    }

    pub(crate) fn chosen(&self) -> Option<&Point> {
        let chosen = self.chosen.as_deref()?;
        self.networks.points.iter().find(|point| point.id == chosen)
    }

    pub(crate) fn joining(&self) -> Option<&Joining> {
        self.joining.as_ref()
    }

    pub(crate) fn passphrase(&self) -> &TextDocument {
        &self.passphrase
    }

    pub(crate) fn choose(&mut self, index: usize) {
        let Some(point) = self.networks.points.get(index) else {
            return;
        };
        if self.chosen.as_deref() != Some(point.id.as_str()) {
            self.passphrase.reset("");
            self.joining = None;
        }
        self.chosen = Some(point.id.clone());
    }

    pub(crate) fn needs_passphrase(&self) -> bool {
        self.chosen()
            .is_some_and(|point| point.secure && !point.saved && !point.joined)
    }

    pub(crate) fn join(&mut self) {
        let Some(point) = self.chosen().cloned() else {
            return;
        };
        let passphrase = self.passphrase.text();
        self.joining = Some(Joining::Connecting(point.id.clone()));
        match &self.source {
            Source::Live { network, state, .. } => {
                let found = state
                    .networks()
                    .into_iter()
                    .find(|access| access.id.as_str() == point.id)
                    .cloned();
                match found {
                    Some(access) => network.join(&access, passphrase),
                    None => self.joining = None,
                }
            }
            Source::Demo => {
                let refused = point.secure && passphrase.chars().count() < DEMO_PASSPHRASE_MINIMUM;
                let id = point.id.clone();
                after(DEMO_JOIN, move |installer: &mut Installer| {
                    installer.demo_joined(id.clone(), refused);
                });
            }
            Source::Idle => self.joining = None,
        }
    }

    pub(crate) fn demo_joined(&mut self, id: String, refused: bool) {
        if refused {
            self.joining = Some(Joining::Refused {
                point: id,
                reason: tr!("installer.network.demo-refused").to_string(),
            });
            return;
        }
        self.joining = None;
        self.networks = demo_networks(Some(&id));
    }

    pub(crate) fn scan(&self) {
        if let Source::Live { network, .. } = &self.source {
            network.look();
        }
    }

    pub(crate) fn use_wireless(&self, on: bool) {
        if let Source::Live { network, .. } = &self.source {
            network.use_wireless(on);
        }
    }
}

fn live_networks(state: &State) -> Networks {
    let snapshot = &state.snapshot;
    let wired = snapshot
        .devices_of(DeviceKind::Ethernet)
        .any(|device| device.state == DeviceState::Connected);
    let radio = match (state.radio(), state.is_wireless_on()) {
        (None, _) => Radio::Missing,
        (Some(_), false) => Radio::Off,
        (Some(_), true) => Radio::On,
    };
    let points = state
        .networks()
        .into_iter()
        .filter(|access| !access.ssid.as_bytes().is_empty())
        .map(point)
        .collect();
    Networks {
        online: snapshot.connectivity == Connectivity::Full,
        wired,
        radio,
        points,
    }
}

fn point(access: &AccessPoint) -> Point {
    Point {
        id: access.id.as_str().to_owned(),
        name: access.ssid.name().into_owned(),
        bars: access.bars(),
        secure: access.security != Security::Open,
        saved: access.saved.is_some(),
        joined: access.in_use,
    }
}

const DEMO_POINTS: &[(&str, Bars, bool)] = &[
    ("Rikka-5G", Bars::Four, true),
    ("Rikka-2.4G", Bars::Three, true),
    ("Cafe Free Wi-Fi", Bars::Two, false),
    ("Neighbour", Bars::One, true),
];

fn demo_networks(joined: Option<&str>) -> Networks {
    Networks {
        online: joined.is_some(),
        wired: false,
        radio: Radio::On,
        points: DEMO_POINTS
            .iter()
            .map(|(name, bars, secure)| Point {
                id: (*name).to_owned(),
                name: (*name).to_owned(),
                bars: *bars,
                secure: *secure,
                saved: joined == Some(*name),
                joined: joined == Some(*name),
            })
            .collect(),
    }
}
