use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::display::Display;
use crate::error::{Error, Result};
use crate::gamescope::Gamescope;
use crate::overlay::MangoHud;
use crate::upscaling::Upscaling;

const MANAGED_PREFIXES: &[&str] = &[
    "PROTON_",
    "STEAM_COMPAT_",
    "PRESSURE_VESSEL_",
    "WINEPREFIX",
    "UMU_",
    "MANGOHUD",
    "DXVK_HDR",
];

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RunnerChoice {
    #[default]
    Default,
    Named(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LaunchSettings {
    pub runner: RunnerChoice,
    pub display: Display,
    pub gamescope: Option<Gamescope>,
    pub mangohud: Option<MangoHud>,
    pub upscaling: Upscaling,
    pub shader_async: bool,
    pub protonfixes: Option<String>,
    pub environment: BTreeMap<String, String>,
}

impl LaunchSettings {
    pub fn validate(&self) -> Result<()> {
        if let Some(gamescope) = &self.gamescope {
            gamescope.validate()?;
        }
        self.environment
            .keys()
            .try_for_each(|name| validate_variable(name))
    }
}

fn validate_variable(name: &str) -> Result<()> {
    let mut characters = name.chars();
    let valid = characters
        .next()
        .is_some_and(|first| first == '_' || first.is_ascii_alphabetic())
        && characters.all(|character| character == '_' || character.is_ascii_alphanumeric());
    if !valid {
        return Err(Error::VariableName(name.to_owned()));
    }
    if MANAGED_PREFIXES
        .iter()
        .any(|prefix| name.starts_with(prefix))
    {
        return Err(Error::ManagedVariable(name.to_owned()));
    }
    Ok(())
}
