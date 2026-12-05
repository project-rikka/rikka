mod handlers;
mod view;

use std::collections::{BTreeMap, HashMap};

use rikka_app::prelude::*;
use windows_runner::{Family, Release, Version};
use windows_runtime::{RuntimeId, Status};

use crate::load::Load;

pub(crate) use view::view;

const FAMILIES: [Family; 5] = [
    Family::GeProton,
    Family::DwProton,
    Family::ProtonCachyOs,
    Family::ProtonEm,
    Family::UmuProton,
];

#[derive(Clone, Debug, PartialEq)]
struct Releases {
    releases: Vec<Release>,
    next: Option<u32>,
}

#[derive(Debug)]
struct Update {
    family: Family,
    installed: Version,
    update: Result<Option<Release>, String>,
}

#[derive(Debug)]
struct InstallJob {
    tag: String,
    cancel: CancelToken,
    fraction: Option<f32>,
    extracting: bool,
}

#[derive(Debug)]
struct RuntimeJob {
    id: RuntimeId,
    cancel: CancelToken,
    fraction: Option<f32>,
    extracting: bool,
}

#[derive(Clone, Copy, Debug)]
struct Transfer {
    fraction: Option<f32>,
    extracting: bool,
}

#[derive(Debug, Default)]
pub(crate) struct RunnersPage {
    family: Option<Family>,
    releases: HashMap<Family, Load<Releases>>,
    loading_more: bool,
    updates: Option<Load<Vec<Update>>>,
    install: Option<InstallJob>,
    runtimes: BTreeMap<RuntimeId, Load<Status>>,
    runtime_job: Option<RuntimeJob>,
    pub(crate) rejected: Vec<String>,
    error: Option<String>,
    runtime_error: Option<String>,
}

impl RunnersPage {
    fn family(&self) -> Family {
        self.family.unwrap_or(Family::GeProton)
    }
}
