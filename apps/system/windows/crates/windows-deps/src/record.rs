use std::collections::BTreeMap;

use jiff::Timestamp;
use rikka_file_format::JsonFormat;
use serde::{Deserialize, Serialize};
use windows_prefix::Prefix;

use crate::dependency::Dependency;
use crate::error::Result;

const FORMAT: JsonFormat = JsonFormat::new("rikka-windows-dependencies");

const FILE: &str = "dependencies.json";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Installed {
    dependencies: BTreeMap<String, InstalledDependency>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledDependency {
    pub version: String,
    #[serde(with = "timestamp")]
    pub installed: Timestamp,
}

impl Installed {
    #[must_use]
    pub fn contains(&self, id: &str) -> bool {
        self.dependencies.contains_key(id)
    }

    #[must_use]
    pub fn get(&self, id: &str) -> Option<&InstalledDependency> {
        self.dependencies.get(id)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &InstalledDependency)> {
        self.dependencies
            .iter()
            .map(|(id, installed)| (id.as_str(), installed))
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.dependencies.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.dependencies.is_empty()
    }
}

pub fn installed(prefix: &Prefix) -> Result<Installed> {
    let path = prefix.root().join(FILE);
    if !path.exists() {
        return Ok(Installed::default());
    }
    Ok(FORMAT.load(path)?)
}

pub(crate) fn record(prefix: &Prefix, dependency: &Dependency) -> Result<()> {
    let mut installed = installed(prefix)?;
    installed.dependencies.insert(
        dependency.id.to_owned(),
        InstalledDependency {
            version: dependency.version.to_owned(),
            installed: Timestamp::now(),
        },
    );
    Ok(FORMAT.save(prefix.root().join(FILE), &installed)?)
}

mod timestamp {
    use jiff::Timestamp;
    use serde::de::Error as _;
    use serde::{Deserialize, Deserializer, Serializer};

    pub(super) fn serialize<S: Serializer>(
        time: &Timestamp,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.collect_str(time)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Timestamp, D::Error> {
        String::deserialize(deserializer)?
            .parse()
            .map_err(D::Error::custom)
    }
}
