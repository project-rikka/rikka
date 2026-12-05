use std::collections::BTreeMap;
use std::path::Path;

use windows_runner::{Family, Identity, Runner, Version};

use crate::host::Host;

const WINEWAYLAND: &str = "files/lib/wine/x86_64-unix/winewayland.so";

const NVAPI: &str = "files/lib/wine/nvapi";

const PROTONFIXES: &str = "protonfixes";

const DXVK_LOW_LATENCY: &str = "files/lib/wine/dxvk-low-latency";

const MODERN_MAJOR: &str = "10";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Feature {
    WaylandDriver,
    Hdr,
    Gamescope,
    Nvapi,
    DlssUpgrade,
    Fsr4Upgrade,
    XessUpgrade,
    ShaderAsync,
    Protonfixes,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Support {
    Available,
    Unavailable(Reason),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reason {
    UnknownRunner,
    OutdatedRunner { minimum: Version },
    NotInFamily(Family),
    MissingFromRunner(&'static str),
    MissingTool(&'static str),
    NoHdrOutput,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HdrSwitch {
    ProtonEnableHdr,
    DxvkHdr,
}

struct Row {
    family: Family,
    hdr: HdrSwitch,
    features: &'static [(Feature, &'static [&'static str])],
}

const ROWS: [Row; 5] = [
    Row {
        family: Family::GeProton,
        hdr: HdrSwitch::ProtonEnableHdr,
        features: &[
            (Feature::WaylandDriver, &[WINEWAYLAND]),
            (Feature::Nvapi, &[NVAPI]),
            (Feature::DlssUpgrade, &[PROTONFIXES]),
            (Feature::Fsr4Upgrade, &[PROTONFIXES]),
            (Feature::XessUpgrade, &[PROTONFIXES]),
            (Feature::Protonfixes, &[PROTONFIXES]),
        ],
    },
    Row {
        family: Family::DwProton,
        hdr: HdrSwitch::DxvkHdr,
        features: &[
            (Feature::WaylandDriver, &[WINEWAYLAND]),
            (Feature::Nvapi, &[NVAPI]),
            (Feature::DlssUpgrade, &[PROTONFIXES]),
            (Feature::Fsr4Upgrade, &[PROTONFIXES]),
            (Feature::XessUpgrade, &[PROTONFIXES]),
            (Feature::ShaderAsync, &[DXVK_LOW_LATENCY]),
            (Feature::Protonfixes, &[PROTONFIXES]),
        ],
    },
    Row {
        family: Family::ProtonCachyOs,
        hdr: HdrSwitch::DxvkHdr,
        features: &[
            (Feature::WaylandDriver, &[WINEWAYLAND]),
            (Feature::Nvapi, &[NVAPI]),
            (Feature::DlssUpgrade, &[]),
            (Feature::Fsr4Upgrade, &[]),
            (Feature::XessUpgrade, &[]),
            (Feature::Protonfixes, &[PROTONFIXES]),
        ],
    },
    Row {
        family: Family::ProtonEm,
        hdr: HdrSwitch::DxvkHdr,
        features: &[
            (Feature::WaylandDriver, &[WINEWAYLAND]),
            (Feature::Nvapi, &[NVAPI]),
            (Feature::Protonfixes, &[PROTONFIXES]),
        ],
    },
    Row {
        family: Family::UmuProton,
        hdr: HdrSwitch::DxvkHdr,
        features: &[
            (Feature::Nvapi, &[NVAPI]),
            (Feature::Protonfixes, &[PROTONFIXES]),
        ],
    },
];

const UNKNOWN_FEATURES: &[(Feature, &[&str])] = &[(Feature::Nvapi, &[NVAPI])];

const RUNNER_FEATURES: [Feature; 7] = [
    Feature::WaylandDriver,
    Feature::Nvapi,
    Feature::DlssUpgrade,
    Feature::Fsr4Upgrade,
    Feature::XessUpgrade,
    Feature::ShaderAsync,
    Feature::Protonfixes,
];

const _: () = {
    let mut index = 0;
    while index < ROWS.len() {
        assert!(ROWS[index].family as usize == index);
        index += 1;
    }
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Capabilities {
    support: BTreeMap<Feature, Support>,
    hdr: HdrSwitch,
}

impl Capabilities {
    #[must_use]
    pub fn inspect(runner: &Runner, host: &Host) -> Capabilities {
        let (features, hdr, gate) = match &runner.identity {
            None => (
                UNKNOWN_FEATURES,
                HdrSwitch::DxvkHdr,
                Some(Reason::UnknownRunner),
            ),
            Some(Identity { family, version }) => {
                let row = &ROWS[*family as usize];
                let minimum = Version::new(MODERN_MAJOR);
                let gate = (*version < minimum).then_some(Reason::OutdatedRunner { minimum });
                (row.features, row.hdr, gate)
            }
        };
        let mut support = BTreeMap::new();
        for feature in RUNNER_FEATURES {
            let found = features.iter().find(|(offered, _)| *offered == feature);
            let state = match (found, &gate) {
                (Some((_, evidence)), None | Some(Reason::UnknownRunner)) => {
                    evidence_support(&runner.path, evidence)
                }
                (Some(_), Some(reason)) => Support::Unavailable(reason.clone()),
                (None, _) => Support::Unavailable(match &runner.identity {
                    Some(identity) => Reason::NotInFamily(identity.family),
                    None => Reason::UnknownRunner,
                }),
            };
            support.insert(feature, state);
        }
        let gamescope = match host.gamescope() {
            Some(_) => Support::Available,
            None => Support::Unavailable(Reason::MissingTool("gamescope")),
        };
        let hdr_output = support[&Feature::WaylandDriver] == Support::Available
            || gamescope == Support::Available;
        support.insert(Feature::Gamescope, gamescope);
        support.insert(
            Feature::Hdr,
            match hdr_output {
                true => Support::Available,
                false => Support::Unavailable(Reason::NoHdrOutput),
            },
        );
        Capabilities { support, hdr }
    }

    #[must_use]
    pub fn support(&self, feature: Feature) -> &Support {
        &self.support[&feature]
    }

    #[must_use]
    pub fn has(&self, feature: Feature) -> bool {
        *self.support(feature) == Support::Available
    }

    pub(crate) fn hdr_switch(&self) -> HdrSwitch {
        self.hdr
    }
}

fn evidence_support(runner: &Path, evidence: &[&'static str]) -> Support {
    match evidence
        .iter()
        .find(|relative| !runner.join(relative).exists())
    {
        Some(missing) => Support::Unavailable(Reason::MissingFromRunner(missing)),
        None => Support::Available,
    }
}
