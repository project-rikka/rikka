use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;

use tokio::process::Command;

const IGNORED: [&str; 5] = ["_", "OLDPWD", "PWD", "SHELL", "SHLVL"];

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Environment {
    changes: Vec<Change>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Set { name: OsString, value: OsString },
    Unset { name: OsString },
}

impl Environment {
    pub(crate) fn from_dumps(dumps: &[u8]) -> Option<Environment> {
        let mut entries = dumps.split(|byte| *byte == 0);
        let before = variables(entries.by_ref().take_while(|entry| !entry.is_empty()));
        let after = variables(entries);
        if after.is_empty() {
            return None;
        }

        let set = after
            .iter()
            .filter(|(name, value)| before.get(*name) != Some(*value))
            .map(|(name, value)| Change::Set {
                name: name.to_os_string(),
                value: value.to_os_string(),
            });
        let unset = before
            .keys()
            .filter(|name| !after.contains_key(*name))
            .map(|name| Change::Unset {
                name: name.to_os_string(),
            });
        Some(Environment {
            changes: set
                .chain(unset)
                .filter(|change| !is_ignored(change.name()))
                .collect(),
        })
    }

    #[must_use]
    pub fn changes(&self) -> &[Change] {
        &self.changes
    }

    pub(crate) fn apply(&self, command: &mut Command) {
        for change in &self.changes {
            match change {
                Change::Set { name, value } => command.env(name, value),
                Change::Unset { name } => command.env_remove(name),
            };
        }
    }
}

impl Change {
    #[must_use]
    pub fn name(&self) -> &OsStr {
        match self {
            Change::Set { name, .. } | Change::Unset { name } => name,
        }
    }
}

fn is_ignored(name: &OsStr) -> bool {
    IGNORED.iter().any(|ignored| OsStr::new(ignored) == name)
}

fn variables<'a>(entries: impl Iterator<Item = &'a [u8]>) -> HashMap<&'a OsStr, &'a OsStr> {
    entries
        .filter_map(|entry| {
            let equals = entry.iter().position(|byte| *byte == b'=')?;
            let (name, value) = (&entry[..equals], &entry[equals + 1..]);
            (!name.is_empty()).then(|| (OsStr::from_bytes(name), OsStr::from_bytes(value)))
        })
        .collect()
}
