use std::path::PathBuf;
use std::time::Duration;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use windows_prefix::{Prefix, PrefixId};
use windows_settings::LaunchSettings;

use crate::error::{Error, Result};
use crate::fields;
use crate::id::AppId;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Target {
    Prefix { windows_path: String },
    Host { path: PathBuf },
}

impl Target {
    #[must_use]
    pub fn host_path(&self, prefix: &Prefix) -> Option<PathBuf> {
        match self {
            Target::Prefix { windows_path } => prefix.to_unix_path(windows_path),
            Target::Host { path } => Some(path.clone()),
        }
    }

    fn validate(&self) -> Result<()> {
        match self {
            Target::Prefix { windows_path } => {
                let mut characters = windows_path.chars();
                let drive = characters.next().is_some_and(|c| c.is_ascii_alphabetic())
                    && characters.next() == Some(':')
                    && matches!(characters.next(), Some('\\' | '/'));
                if drive {
                    Ok(())
                } else {
                    Err(Error::NotWindowsPath(windows_path.clone()))
                }
            }
            Target::Host { path } if path.is_absolute() => Ok(()),
            Target::Host { path } => Err(Error::RelativeHostPath { path: path.clone() }),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Origin {
    Added,
    Detected { shortcut: String },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    #[default]
    Game,
    Application,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct App {
    pub id: AppId,
    pub name: String,
    pub kind: Kind,
    pub prefix: PrefixId,
    pub target: Target,
    pub arguments: Vec<String>,
    pub working_directory: Option<String>,
    pub settings: LaunchSettings,
    pub icon: Option<PathBuf>,
    #[serde(with = "fields::timestamp")]
    pub added: Timestamp,
    #[serde(with = "fields::optional_timestamp")]
    pub last_played: Option<Timestamp>,
    #[serde(with = "fields::seconds")]
    pub play_time: Duration,
    pub origin: Origin,
}

impl App {
    #[must_use]
    pub fn new(name: impl Into<String>, prefix: PrefixId, target: Target) -> App {
        App {
            id: AppId::generate(),
            name: name.into(),
            kind: Kind::default(),
            prefix,
            target,
            arguments: Vec::new(),
            working_directory: None,
            settings: LaunchSettings::default(),
            icon: None,
            added: Timestamp::now(),
            last_played: None,
            play_time: Duration::ZERO,
            origin: Origin::Added,
        }
    }

    pub fn validate(&self) -> Result<()> {
        if self.name.trim().is_empty() {
            return Err(Error::EmptyName);
        }
        self.target.validate()?;
        Ok(self.settings.validate()?)
    }
}
